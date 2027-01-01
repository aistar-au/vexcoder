use super::super::stream_block::{StreamBlock, ToolStatus};
use super::calls::{CorrectionBudget, RoundCalls};
use super::core::Produced;
use super::core::{CompletedToolCall, emit_server_metadata_update};
use super::prompt_log::RewriteCause;
use super::results::RoundResults;
use super::{
    ConversationManager, ConversationStreamUpdate, PulseToolPolicy, history::*, streaming::*,
    tools::*,
};
use crate::runtime::backend::ModelBackend;
use crate::runtime::json_handoff::RecoveryDecision;
use crate::runtime::policy::{RuntimeCorePolicy, default_runtime_policy};
use crate::runtime::task_document::PulseOutcome;
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::{RuntimeSignal, TokenUsageEnvelope};
use crate::tools::pulse_ledger::ApprovedWrite;
use crate::types::{ApiMessage, Content, ContentBlock};
use crate::usage::PulseTokens;
use anyhow::Result;
use futures::StreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use tokio::sync::mpsc;

const REPEATED_CALL: &str = "Not run. The same call was already answered.";

impl ConversationManager {
    fn push_recovery(
        &mut self,
        checks: Option<&crate::runtime::edit_loop::FileChecks>,
        blocked_read: Option<String>,
        fallback: &str,
    ) {
        if let Some(read) = checks
            .and_then(|state| state.recovery_read(&self.tool_operator, &self.ledger))
            .or(blocked_read)
        {
            self.push_feedback(read);
        } else {
            self.push_user_message(fallback.into(), None);
        }
    }

    fn finish_skipped_calls(
        &mut self,
        blocks: &[ContentBlock],
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
        reason: impl Fn(&str) -> String,
    ) {
        for block in blocks {
            if let ContentBlock::ToolUse { id, .. } = block {
                self.set_tool_call_status(id, ToolStatus::Cancelled, updates);
                self.push_tool_result_block(
                    StreamBlock::ToolResult {
                        evidence: None,
                        tool_call_id: id.clone(),
                        output: reason(id),
                        is_error: true,
                    },
                    updates,
                );
            }
        }
    }

    fn record_tool_writes(
        &mut self,
        id: &str,
        proposal: std::sync::Arc<Vec<ApprovedWrite>>,
        command: Option<Vec<ApprovedWrite>>,
        checks: Option<&mut crate::runtime::edit_loop::FileChecks>,
    ) -> Result<()> {
        let writes = match command {
            Some(files) => self.ledger.command_changes(&self.tool_operator, files)?,
            None => std::sync::Arc::try_unwrap(proposal)
                .map_err(|_| anyhow::anyhow!("Write still in progress"))?,
        };
        if !writes.is_empty() {
            self.ledger.record(&self.tool_operator, id, writes)?;
            if let Some(checks) = checks {
                crate::runtime::EditLoop::check_after_write(
                    checks,
                    &self.ledger,
                    self.tool_operator.working_dir(),
                )?;
            }
        }
        Ok(())
    }

    pub async fn send_message_with_policy(
        &mut self,
        content: String,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
        turn_tool_policy: PulseToolPolicy,
        shared_prefix_context: Option<String>,
    ) -> Result<String> {
        self.send_turn(
            content,
            stream_delta_tx,
            turn_tool_policy,
            shared_prefix_context,
            None,
        )
        .await
    }

    pub(crate) async fn send_turn(
        &mut self,
        content: String,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
        turn_tool_policy: PulseToolPolicy,
        shared_prefix_context: Option<String>,
        mut checks: Option<&mut crate::runtime::edit_loop::FileChecks>,
    ) -> Result<String> {
        self.last_turn_tokens = PulseTokens::default();
        if !matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. }) {
            self.ledger = Default::default();
        }
        self.prompt_log.question_list = None;
        self.ledger.refused_renames.clear();
        self.tool_operator.begin_pulse();
        self.all_output_kept()?;
        // The targeted study opts in by registry or explicit window. Preserve
        // full-profile handoff and the P03 transport bounds on other sessions.
        let admitted_history = self.client.targeted_reads() || self.ledger.verification_reads;
        let original_user_input = content.clone();
        self.ensure_task_doc();
        self.begin_turn_doc(content.clone(), turn_tool_policy);
        let cache_hint = self.shared_prefix_cache_hint(shared_prefix_context.as_deref());
        self.push_user_message(content, cache_hint);
        if let Some(response) =
            builtin_supported_git_tools_response(&original_user_input, &self.client.offered_tools())
        {
            self.api_messages.push(ApiMessage {
                role: "assistant".to_string(),
                content: Content::Text(response.clone()),
                cache_hint: None,
            });
            emit_text_update(stream_delta_tx, response.clone());
            self.finish_turn_doc(PulseOutcome::Completed, PulseTokens::default());
            return Ok(response);
        }
        let mut turn_user_anchor_index = self.api_messages.len().saturating_sub(1);

        let core_policy = default_runtime_policy();
        let repeat_instruction = match turn_tool_policy {
            PulseToolPolicy::EditLoop { read_only: false } => {
                crate::runtime::policy::REPEATED_EDIT_INSTRUCTION
            }
            _ => core_policy.repeated_tool_round_instruction(),
        };
        let mut correction_budget = CorrectionBudget::default();
        let mut corrections = HashSet::new();
        let requires_tool_evidence = !matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. })
            && core_policy.request_requires_tool_evidence(&original_user_input);
        let limits = resolve_history_limits(self.client.is_local_endpoint());
        let tool_timeout = resolve_tool_timeout(self.client.is_local_endpoint());
        let max_tool_rounds = resolve_max_tool_rounds(self.client.is_local_endpoint());
        let require_tool_approval = tool_approval_enabled(self.client.is_local_endpoint());
        let history_keep_turns = resolve_history_keep_turns();
        let mut rounds = 0usize;
        let mut forced_tool_retry_count = 0usize;
        let mut saw_any_tool_round = false;
        let mut previous_round_signature: Option<Vec<String>> = None;
        let mut seen_read_only_signatures: HashSet<Vec<String>> = HashSet::new();
        let mut rounds_without_progress = 0;
        let mut count_reads = false;
        const REMIND_AT: u8 = 3;
        let mut repeated_read_only_rounds = 0usize;
        let mut repeated_mutating_rounds = 0usize;
        let mut repeated_round_nudge_used = false;
        let mut final_answer_attempted = false;
        let mut last_assistant_text_for_history = String::new();
        let mut turn_tokens = PulseTokens::default();
        let mut overflow_retry_count = 0usize;
        let mut preserve_current_user_on_overflow = false;
        let retrying = self.ledger.retrying();
        // A retry starts with no delivered reads, even if the previous
        // attempt left a partial change in the current step.
        if retrying
            && self.ledger.verification_reads
            && let Some(read) = checks
                .as_deref()
                .and_then(|state| state.read_for_edit(&self.tool_operator, &self.ledger))
        {
            self.push_feedback(read);
        }
        let track_read = !admitted_history
            && (retrying || checks.as_ref().is_some_and(|c| !c.baseline().is_empty()));
        if !retrying {
            self.edit_instruction = None;
        }
        if !retrying && !admitted_history {
            self.noted_cut(RewriteCause::BudgetPrune, |this| {
                this.condense_old_tool_results(history_keep_turns)
            });
        }

        let ctx_window = self.client.context_window_tokens();
        if !retrying
            && (!admitted_history || self.compaction_config.enabled)
            && let Some((before, after, _heuristic_content)) =
                self.run_proactive_compaction(ctx_window, requires_tool_evidence)
        {
            turn_user_anchor_index = turn_user_anchor_index.saturating_sub(before - after);
            preserve_current_user_on_overflow = true;
            self.prompt_log.compactions += 1;
            let display_summary = format!("{before} → {after} messages (proactive)");
            emit_stream_update(
                stream_delta_tx,
                ConversationStreamUpdate::ContextCompacted {
                    messages_before: before,
                    messages_after: after,
                    summary: display_summary,
                },
            );
        }

        loop {
            self.unless_cancelled().await;
            self.all_output_kept()
                .map_err(|error| self.fail(error, turn_tokens))?;
            self.advance_round_start();
            if retrying && !admitted_history {
                let task = checks
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Missing retry task"))?;
                turn_user_anchor_index = self.noted_cut(RewriteCause::Retry, |this| {
                    this.prune_retry_history(
                        limits.max_api_messages,
                        turn_user_anchor_index,
                        rounds,
                        task.instruction(),
                    )
                });
            } else if !admitted_history {
                turn_user_anchor_index = self.noted_cut(RewriteCause::BudgetPrune, |this| {
                    this.prune_message_history_preserving(
                        limits.max_api_messages,
                        turn_user_anchor_index,
                    )
                });
            }
            rounds += 1;
            if rounds > max_tool_rounds {
                if !final_answer_attempted {
                    final_answer_attempted = true;
                    self.api_messages.push(ApiMessage {
                        role: "user".to_string(),
                        content: Content::Text(core_policy.final_answer_instruction().to_string()),
                        cache_hint: None,
                    });
                } else {
                    let msg = render_loop_limit_guard_message(
                        &last_assistant_text_for_history,
                        max_tool_rounds,
                    );
                    if !matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. })
                        && let Some(guard_line) =
                            msg.lines().find(|l| l.starts_with("[loop guard]"))
                    {
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(guard_line.to_string()),
                        );
                    }
                    self.ledger.round_limit = Some(max_tool_rounds as u32);
                    self.finish_turn_doc(PulseOutcome::MaxTurnsReached, PulseTokens::default());
                    return Ok(msg);
                }
            }

            let mut counted = 0;
            let mut prompt = None;
            let mut reminder = None;
            let mut rereads = self.ledger.visible_rereads;
            if admitted_history {
                if !retrying && checks.is_some() {
                    self.edit_instruction = Some(turn_user_anchor_index);
                }
                // Budget the reminder with this request only. Recheck coverage
                // after pruning and commit the count once the request succeeds.
                let reserve =
                    count_reads && rereads < REMIND_AT && self.visible_rereads() >= REMIND_AT;
                if reserve {
                    self.push_recovery(checks.as_deref(), None, repeat_instruction);
                }
                let admission = self.admit_request(turn_user_anchor_index, 0);
                if reserve {
                    reminder = self.api_messages.pop();
                }
                let admitted = admission.map_err(|error| self.fail(error, turn_tokens))?;
                if count_reads {
                    rereads = self.visible_rereads();
                    if rereads < REMIND_AT {
                        reminder = None;
                    }
                }
                turn_user_anchor_index = admitted.question;
                counted = admitted.counted;
                prompt = Some(admitted.prompt);
                if admitted.cut.is_some() {
                    repeated_round_nudge_used = false;
                }
                let rewrites = self.rewrites_before_sending();
                tracing::debug!(counted, prompt = admitted.prompt, cut=?admitted.cut, rewrites=?rewrites, "history admission");
            }
            let mut request = self.request_messages();
            request.extend(reminder);
            let mut stream = match self.client.stream_with_budget(&request, prompt).await {
                Ok((s, stamp)) => {
                    if let Some(stamp) = stamp {
                        self.record_delivery(stamp, &request);
                    }
                    overflow_retry_count = 0;
                    s
                }
                Err(e)
                    if admitted_history
                        && overflow_retry_count == 0
                        && crate::api::client::is_context_overflow(&e.to_string()) =>
                {
                    self.learn_from_refusal(&e, counted);
                    overflow_retry_count += 1;
                    rounds -= 1;
                    continue;
                }
                Err(e)
                    if !retrying
                        && !admitted_history
                        && overflow_retry_count < 3
                        && crate::api::client::is_context_overflow(&e.to_string()) =>
                {
                    let keep_messages = match overflow_retry_count {
                        0 => 4,
                        1 => 2,
                        _ => 1,
                    };
                    let before = self.api_messages.len();
                    self.noted_cut(RewriteCause::BudgetPrune, |this| {
                        if preserve_current_user_on_overflow {
                            turn_user_anchor_index = this.compact_for_context_overflow_preserving(
                                keep_messages,
                                turn_user_anchor_index,
                            );
                        } else {
                            let _ = this.compact_for_context_overflow_preserving(
                                keep_messages,
                                this.api_messages.len(),
                            );
                        }
                    });
                    let after = self.api_messages.len();
                    overflow_retry_count += 1;
                    let summary = format!(
                        "compacted {} → {} messages to fit server window (keep {})",
                        before, after, keep_messages
                    );
                    emit_stream_update(
                        stream_delta_tx,
                        ConversationStreamUpdate::ContextCompacted {
                            messages_before: before,
                            messages_after: after,
                            summary,
                        },
                    );
                    rounds -= 1;
                    continue;
                }
                Err(e) => {
                    self.finish_turn_doc(
                        PulseOutcome::Failed {
                            message: e.to_string(),
                        },
                        turn_tokens,
                    );
                    return Err(e);
                }
            };
            drop(request);
            self.ledger.visible_rereads = rereads;
            count_reads = false;
            let mut assistant_text = String::new();
            let mut tool_use_blocks = Vec::new();
            let mut calls = RoundCalls::begin(
                &mut correction_budget,
                matches!(
                    turn_tool_policy,
                    PulseToolPolicy::EditLoop { read_only: false }
                ),
            );
            let mut pending_tool_block_indices = VecDeque::new();
            let mut visible_blocks = HashSet::new();
            let mut block_tool_call_ids: HashMap<usize, String> = HashMap::new();
            let mut completed_tool_call_ids = HashSet::new();
            let mut stream_usage = None;
            let mut recovery = None;
            while let Some(signal_outcome) = stream.next().await {
                let mut envelope = match signal_outcome {
                    Ok(envelope) => envelope,
                    Err(error) => {
                        self.finish_turn_doc(
                            PulseOutcome::Failed {
                                message: error.to_string(),
                            },
                            turn_tokens,
                        );
                        return Err(error);
                    }
                };

                if let Err(error) = calls.bind(&mut envelope.signal, envelope.call_origin, self) {
                    self.finish_turn_doc(
                        PulseOutcome::Failed {
                            message: error.to_string(),
                        },
                        turn_tokens,
                    );
                    return Err(error);
                }
                let signal = envelope.signal;
                match signal.clone() {
                    RuntimeSignal::PulseStart { .. } => {}
                    RuntimeSignal::TranscriptLine { line } => {
                        self.apply_doc_delta(signal);
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(line),
                        );
                    }
                    RuntimeSignal::TranscriptBlockStart { index, block } => match &block {
                        StreamBlock::Thinking { .. } => {}
                        StreamBlock::FinalText { content } => {
                            visible_blocks.insert(index);
                            assistant_text.push_str(content);
                            self.apply_doc_delta(signal);
                            self.emit_stream_block_start_update(index, block, stream_delta_tx);
                        }
                        StreamBlock::ToolCall { .. } => {
                            pending_tool_block_indices.push_back(index);
                        }
                        StreamBlock::ToolResult { .. } => {
                            self.emit_stream_block_start_update(index, block, stream_delta_tx);
                        }
                    },
                    RuntimeSignal::TranscriptBlockDelta { index, delta } => {
                        if visible_blocks.contains(&index) {
                            assistant_text.push_str(&delta);
                            self.apply_doc_delta(signal);
                            emit_stream_update(
                                stream_delta_tx,
                                ConversationStreamUpdate::BlockDelta { index, delta },
                            );
                        }
                    }
                    RuntimeSignal::TranscriptBlockComplete { index } => {
                        if visible_blocks.remove(&index) {
                            self.apply_doc_delta(signal);
                        } else if !block_tool_call_ids.contains_key(&index) {
                            continue;
                        }
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::BlockComplete { index },
                        );
                    }
                    RuntimeSignal::TranscriptBlockPhaseUpdated { .. }
                    | RuntimeSignal::ToolCallStatusUpdated { .. }
                    | RuntimeSignal::ApprovalRequest { .. }
                    | RuntimeSignal::ApprovalResolved { .. }
                    | RuntimeSignal::ValidationResult { .. }
                    | RuntimeSignal::MaxTurnsReached { .. } => {
                        self.apply_doc_delta(signal);
                    }
                    RuntimeSignal::ToolCallStarted {
                        tool_call_id,
                        tool_name,
                        arguments,
                        started_at,
                        ..
                    } => {
                        if let Some(started_at) = parse_runtime_timestamp(&started_at) {
                            self.record_tool_call_started_at(&tool_call_id, started_at);
                        }

                        if let Some(index) = pending_tool_block_indices.pop_front() {
                            block_tool_call_ids.insert(index, tool_call_id.clone());
                            self.emit_stream_block_start_update(
                                index,
                                StreamBlock::ToolCall {
                                    id: tool_call_id.clone(),
                                    name: tool_name.clone(),
                                    input: arguments.clone(),
                                    status: ToolStatus::Pending,
                                },
                                stream_delta_tx,
                            );
                        }

                        tool_use_blocks.push(ContentBlock::ToolUse {
                            id: tool_call_id,
                            name: tool_name,
                            input: arguments,
                            metadata: None,
                        });
                        self.apply_doc_delta(signal);
                    }
                    // Only the completed, bound call can authorize an effect.
                    RuntimeSignal::ToolCallArgumentsDelta { .. } => {}
                    RuntimeSignal::ToolCallCompleted {
                        evidence,
                        tool_call_id,
                        output,
                        ..
                    }
                    | RuntimeSignal::ToolCallFailed {
                        evidence,
                        tool_call_id,
                        output,
                        ..
                    } => {
                        let is_error = matches!(signal, RuntimeSignal::ToolCallFailed { .. });
                        completed_tool_call_ids.insert(tool_call_id.clone());
                        self.apply_doc_delta(signal);
                        self.publish_result_block(
                            StreamBlock::ToolResult {
                                evidence,
                                tool_call_id,
                                output,
                                is_error,
                            },
                            stream_delta_tx,
                        );
                    }
                    RuntimeSignal::ServerMetadata { metadata } => {
                        emit_server_metadata_update(Some(metadata.as_ref()), stream_delta_tx);
                        self.apply_doc_delta(signal);
                    }
                    RuntimeSignal::UsageUpdated { usage } => {
                        stream_usage = Some(usage);
                    }
                    RuntimeSignal::PulseEnd { usage, .. } => {
                        stream_usage = usage.or(stream_usage);
                    }
                    RuntimeSignal::Error { code, message, .. } => {
                        let mut failure = super::StreamFailure { code, message };
                        if let Some(kind) = envelope.recovery {
                            if let Some(rename) = kind.interrupted_edit()
                                && matches!(
                                    turn_tool_policy,
                                    PulseToolPolicy::EditLoop { read_only: false }
                                )
                                && let Some(state) = checks.as_deref_mut()
                                && !final_answer_attempted
                            {
                                state.cut_rename(rename);
                                accumulate_usage_envelope(&mut turn_tokens, stream_usage.as_ref());
                                return Err(
                                    self.fail(crate::runtime::edit_loop::CutOffEdit, turn_tokens)
                                );
                            }
                            if tool_use_blocks.is_empty() && !final_answer_attempted {
                                let task = checks
                                    .as_deref_mut()
                                    .filter(|_| {
                                        matches!(
                                            turn_tool_policy,
                                            PulseToolPolicy::EditLoop { read_only: false }
                                        )
                                    })
                                    .map(|state| &mut state.task_recoveries);
                                match kind.recover(&mut corrections, task) {
                                    RecoveryDecision::Retry {
                                        prompt,
                                        requests_edit,
                                    } => {
                                        recovery = Some((prompt, requests_edit));
                                        break;
                                    }
                                    RecoveryDecision::Exhausted(message) => {
                                        failure.message = message.into()
                                    }
                                    RecoveryDecision::Unavailable => {}
                                }
                            }
                        }
                        self.finish_turn_doc(
                            PulseOutcome::Failed {
                                message: failure.to_string(),
                            },
                            turn_tokens,
                        );
                        return Err(failure.into());
                    }
                }
            }

            if admitted_history
                && let Some(input) = stream_usage
                    .as_ref()
                    .and_then(|usage| usage.whole_input(self.client.protocol()))
            {
                self.token_ratio.observe(input, counted);
            }
            accumulate_usage_envelope(&mut turn_tokens, stream_usage.as_ref());
            tool_use_blocks.retain(|block| {
                if let ContentBlock::ToolUse { id, .. } = block {
                    !completed_tool_call_ids.contains(id)
                } else {
                    true
                }
            });

            if let Some((prompt, requests_edit)) = recovery {
                self.api_messages.push(ApiMessage {
                    role: "assistant".into(),
                    content: Content::Text(assistant_text),
                    cache_hint: None,
                });
                if requests_edit {
                    self.push_recovery(checks.as_deref(), None, prompt);
                } else {
                    self.push_user_message(prompt.into(), None);
                }
                continue;
            }
            let limit = final_answer_attempted
                && matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. })
                && !tool_use_blocks.is_empty();
            let refusal = if limit {
                Some(format!(
                    "Tool round limit reached ({max_tool_rounds}). No call ran."
                ))
            } else {
                calls.correction_failed(&tool_use_blocks, &mut correction_budget)
            };
            if let Some(message) = refusal {
                self.finish_skipped_calls(&tool_use_blocks, stream_delta_tx, |id| {
                    if limit {
                        message.clone()
                    } else {
                        calls
                            .checked(id)
                            .err()
                            .unwrap_or("The correction failed before dispatch")
                            .to_owned()
                    }
                });
                if limit {
                    self.ledger.round_limit = Some(max_tool_rounds as u32);
                    self.finish_turn_doc(PulseOutcome::MaxTurnsReached, turn_tokens);
                    return Ok(message);
                }
                self.finish_turn_doc(
                    PulseOutcome::Failed {
                        message: message.clone(),
                    },
                    turn_tokens,
                );
                anyhow::bail!(message);
            }
            self.accept_results();
            if let Some(state) = checks.as_deref_mut() {
                state.accept_verification(&self.tool_operator, &self.ledger)?;
            }
            let assistant_text_for_history = assistant_text;
            let use_structured_round =
                self.client.supports_structured_tool_protocol() && calls.written().is_empty();

            let mut inject_repeated_round_nudge = false;
            if !tool_use_blocks.is_empty() {
                saw_any_tool_round = true;
                let current_signature = tool_round_signature(&tool_use_blocks);
                let repeated_signature = previous_round_signature
                    .as_ref()
                    .is_some_and(|previous| previous == &current_signature);
                if !admitted_history && is_read_only_tool_round(&tool_use_blocks) {
                    if !seen_read_only_signatures.insert(current_signature.clone()) {
                        repeated_read_only_rounds += 1;
                    } else {
                        repeated_read_only_rounds = 0;
                    }
                } else {
                    repeated_read_only_rounds = 0;
                }

                if is_mutating_tool_round(&tool_use_blocks) && repeated_signature {
                    repeated_mutating_rounds += 1;
                } else {
                    repeated_mutating_rounds = 0;
                }
                previous_round_signature = Some(current_signature);

                if repeated_mutating_rounds >= 1 {
                    self.finish_skipped_calls(&tool_use_blocks, stream_delta_tx, |_| {
                        REPEATED_CALL.into()
                    });
                    let msg =
                        render_repeated_mutating_tool_guard_message(&assistant_text_for_history);
                    if let Some(guard_line) = msg.lines().find(|l| l.starts_with("[loop guard]")) {
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(guard_line.to_string()),
                        );
                    }
                    self.finish_turn_doc(PulseOutcome::Completed, self.last_turn_tokens);
                    return Ok(msg);
                }

                let has_empty_path_call = tool_use_blocks.iter().any(|block| {
                    if let ContentBlock::ToolUse { name, input, .. } = block {
                        matches!(name.as_str(), "read_file" | "list_files")
                            && missing_read_only_location_prompt(name, input).is_some()
                    } else {
                        false
                    }
                });
                let repeat_threshold = if has_empty_path_call || self.client.is_local_endpoint() {
                    1
                } else {
                    2
                };

                if repeated_read_only_rounds >= repeat_threshold {
                    self.finish_skipped_calls(&tool_use_blocks, stream_delta_tx, |_| {
                        REPEATED_CALL.into()
                    });
                    if !repeated_round_nudge_used
                        && rounds < max_tool_rounds
                        && !has_empty_path_call
                    {
                        repeated_round_nudge_used = true;
                        inject_repeated_round_nudge = true;
                    } else {
                        let msg = render_repeated_tool_guard_message(&assistant_text_for_history);
                        if let Some(guard_line) =
                            msg.lines().find(|l| l.starts_with("[loop guard]"))
                        {
                            emit_stream_update(
                                stream_delta_tx,
                                ConversationStreamUpdate::TranscriptLine(guard_line.to_string()),
                            );
                        }
                        self.finish_turn_doc(PulseOutcome::Completed, self.last_turn_tokens);
                        return Ok(msg);
                    }
                }
            } else {
                previous_round_signature = None;
                repeated_read_only_rounds = 0;
                repeated_mutating_rounds = 0;
            }

            if use_structured_round {
                let mut assistant_content_blocks = Vec::new();
                if !assistant_text_for_history.is_empty() {
                    assistant_content_blocks.push(ContentBlock::Text {
                        text: truncate_for_history(
                            &assistant_text_for_history,
                            limits.max_assistant_history_chars,
                        ),
                        citations: None,
                    });
                }
                assistant_content_blocks.extend(tool_use_blocks.clone());
                calls.remember_ids(self);

                self.api_messages.push(ApiMessage {
                    role: "assistant".to_string(),
                    content: Content::Blocks(assistant_content_blocks),
                    cache_hint: None,
                });
            } else {
                self.api_messages.push(ApiMessage {
                    role: "assistant".to_string(),
                    content: Content::Text(if calls.written().is_empty() {
                        truncate_for_history(
                            &assistant_text_for_history,
                            limits.max_assistant_history_chars,
                        )
                    } else {
                        calls.written().to_owned()
                    }),
                    cache_hint: None,
                });
            }
            last_assistant_text_for_history = assistant_text_for_history.clone();

            if inject_repeated_round_nudge {
                if use_structured_round {
                    let skipped = tool_use_blocks
                        .iter()
                        .filter_map(|block| match block {
                            ContentBlock::ToolUse { id, .. } => Some(ContentBlock::ToolResult {
                                tool_use_id: id.clone(),
                                content: REPEATED_CALL.into(),
                                is_error: true,
                            }),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    self.api_messages.push(ApiMessage {
                        role: "user".into(),
                        content: Content::Blocks(skipped),
                        cache_hint: None,
                    });
                }
                self.push_recovery(checks.as_deref(), None, repeat_instruction);
                continue;
            }

            if tool_use_blocks.is_empty() {
                if self.client.is_local_endpoint()
                    && requires_tool_evidence
                    && !saw_any_tool_round
                    && forced_tool_retry_count < 2
                    && rounds < max_tool_rounds
                {
                    forced_tool_retry_count += 1;
                    self.api_messages.push(ApiMessage {
                        role: "user".to_string(),
                        content: Content::Text(core_policy.tool_retry_instruction().to_string()),
                        cache_hint: None,
                    });
                    continue;
                }
                if self.client.is_local_endpoint() && requires_tool_evidence && !saw_any_tool_round
                {
                    let msg =
                        render_missing_tool_evidence_guard_message(&assistant_text_for_history);
                    if let Some(guard_line) = msg.lines().find(|l| l.starts_with("[loop guard]")) {
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(guard_line.to_string()),
                        );
                    }
                    self.finish_turn_doc(PulseOutcome::Completed, self.last_turn_tokens);
                    return Ok(msg);
                }
                self.last_turn_tokens = turn_tokens;
                self.finish_turn_doc(PulseOutcome::Completed, turn_tokens);
                return Ok(assistant_text_for_history);
            }

            let mut blocked_read = None;
            let mut write_failure = None;
            let mut hook_notices = Vec::new();
            let mut unknown_write = false;
            let mut round =
                RoundResults::new(use_structured_round, limits.max_tool_result_history_chars);
            if should_parallelize_tool_round(&tool_use_blocks, require_tool_approval)
                && !tool_use_blocks.iter().any(|b|matches!(b, ContentBlock::ToolUse {input,..} if input["cursor"].is_string()))
                && let Some(checked) = calls.parallel(&tool_use_blocks)
            {
                let completed_calls = self
                    .execute_parallel_tool_round(
                        &checked,
                        &original_user_input,
                        tool_timeout,
                        true,
                        stream_delta_tx,
                    )
                    .await;

                for mut completed in completed_calls {
                    PostHookFailure::separate(&mut completed.result, &mut hook_notices);
                    if track_read && completed.name == "read_file" && let Ok(output) = &completed.result {
                        self.ledger.delivered_read(&self.tool_operator, rounds, &completed.input, output);
                    }
                    if let Some(file) = self.complete_call(completed, &mut round, stream_delta_tx) {
                        self.ledger.delivered_page(rounds, file);
                    }
                }
            } else {
                for block in tool_use_blocks {
                    if let ContentBlock::ToolUse {id, name, input, ..} = block {
                        let checked = if !hook_notices.is_empty() {
                            Err("Call skipped after a post-tool hook failed.")
                        } else if write_failure.is_some() {
                            Err(if unknown_write {
                                "Call skipped because the previous write result is unknown."
                            } else {
                                "Call skipped after a write conflict."
                            })
                        } else {
                            self.unless_cancelled().await;
                            calls.checked(&id)
                        };
                        let call = match checked {
                            Ok(call) => call,
                            Err(reason) => {
                                let notice = checks.as_deref_mut()
                                    .filter(|_| name == "edit_file" && write_failure.is_none() && hook_notices.is_empty())
                                    .and_then(|state| state.edit_feedback(&self.tool_operator, &mut self.ledger, &id, &input, Err(reason.to_owned())));
                                let reason = notice.as_deref().unwrap_or(reason);
                                self.set_tool_call_status(
                                    &id,
                                    ToolStatus::Cancelled,
                                    stream_delta_tx,
                                );
                                self.push_tool_result_block(
                                    StreamBlock::ToolResult {
                                        evidence: None,
                                        tool_call_id: id.clone(),
                                        output: reason.to_owned(),
                                        is_error: true,
                                    },
                                    stream_delta_tx,
                                );
                                emit_text_update(stream_delta_tx, (reason).to_string());
                                self.refuse_call(&mut round, id, &name, &input, reason);
                                continue;
                            }
                        };

                        // Targeted API edits need an explicit decision even when the
                        // request also asks to read the changed lines.
                        let review_edit = turn_tool_policy == PulseToolPolicy::LocalApi
                            && stream_delta_tx.is_some()
                            && self.client.targeted_edits()
                            && matches!(name.as_str(), "edit_file" | "apply_patch");
                        let guard = if matches!(turn_tool_policy, PulseToolPolicy::EditLoop { read_only: true })
                            && !crate::api::client::is_readonly_tool(&name)
                        {
                            Some(format!("{name} is unavailable during a read-only task"))
                        } else if retrying {
                            self.ledger.retry_guard(&self.tool_operator, rounds, call.name(), call.input())
                                .inspect(|reason| blocked_read = Some(reason.clone()))
                        } else if !review_edit {
                            mutating_tool_read_only_conflict_prompt(&original_user_input, &name)
                        } else {
                            None
                        };
                        if let Some(read_only_guard) = guard {
                            let read_only_guard = checks.as_deref_mut()
                                .filter(|_| name == "edit_file")
                                .and_then(|state| state.edit_feedback(&self.tool_operator, &mut self.ledger, &id, &input, Err(read_only_guard.clone())))
                                .unwrap_or(read_only_guard);
                            self.set_tool_call_status(&id, ToolStatus::Cancelled, stream_delta_tx);
                            self.push_tool_result_block(
                                StreamBlock::ToolResult {
                                    evidence: None,
                                    tool_call_id: id.clone(),
                                    output: read_only_guard.clone(),
                                    is_error: true,
                                },
                                stream_delta_tx,
                            );
                            emit_text_update(stream_delta_tx, read_only_guard.to_string());
                            self.refuse_call(&mut round, id, &name, &input, &read_only_guard);
                            continue;
                        }

                        if let Some(reason) =
                            tests_only_mutation_conflict_prompt(turn_tool_policy, &name, &input)
                                .or_else(|| {
                                    check_patch_content(&self.tool_operator, call)
                                        .err()
                                        .map(|error| error.to_string())
                                })
                        {
                            self.set_tool_call_status(&id, ToolStatus::Cancelled, stream_delta_tx);
                            self.push_tool_result_block(
                                StreamBlock::ToolResult {
                                    evidence: None,
                                    tool_call_id: id.clone(),
                                    output: reason.clone(),
                                    is_error: true,
                                },
                                stream_delta_tx,
                            );
                            emit_text_update(stream_delta_tx, reason.to_string());
                            self.refuse_call(&mut round, id, &name, &input, &reason);
                            continue;
                        }

                        let files = match self.tool_operator.approval_files(&name, &input) {
                            Ok(files) => files,
                            Err(error) => {
                                let failed = CompletedToolCall::new(&id,&name,&input,Err(error),Produced::default());
                                self.complete_call(failed,&mut round,stream_delta_tx);
                                continue;
                            }
                        };
                        let review = match self.review_git(call).await {
                            Ok(review) => review,
                            Err(error) => {
                                let failed = CompletedToolCall::new(&id,&name,&input,Err(error),Produced::default());
                                self.complete_call(failed,&mut round,stream_delta_tx);
                                continue;
                            }
                        };
                        let proposal = matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. })
                            .then(|| {
                                crate::tools::pulse_ledger::PulseLedger::proposal_with_rename(
                                    &self.tool_operator,
                                    call.name(),
                                    call.input(),
                                    |source| checks.as_deref()?.separated_rename(
                                        &self.tool_operator, &self.ledger, call.input(), source,
                                    ),
                                )
                            });
                        if self.ledger.denied_call.is_none()
                            && let (Some(state), Some(Ok(writes))) = (checks.as_deref_mut(), proposal.as_ref())
                        {
                            let refusal = match state.rename_refusal(&self.tool_operator, &self.ledger, writes) {
                                Ok(reason) => reason,
                                Err(error) => {
                                    write_failure = Some(error.to_string());
                                    Some(error.to_string())
                                }
                            };
                            if let Some(reason) = refusal {
                                let mut completed = CompletedToolCall::new(
                                    &id, &name, &input, Err(anyhow::anyhow!("{reason}")), Produced::default(),
                                );
                                if name == "edit_file" && write_failure.is_none() && hook_notices.is_empty() {
                                    completed.rename_notice = state.rename_feedback(
                                        &self.tool_operator, &mut self.ledger, &id, &input, &reason, true,
                                    );
                                }
                                self.complete_call(completed, &mut round, stream_delta_tx);
                                continue;
                            }
                        }
                        let failed_preview = proposal.as_ref().is_some_and(Result::is_err)
                            && checks.as_ref().is_some_and(|state| {
                                ["path", "old_path", "new_path"].iter().any(|key| {
                                    input[*key]
                                        .as_str()
                                        .and_then(|path| {
                                            self.tool_operator.workspace_key(path).ok()
                                        })
                                        .is_some_and(|path| state.baseline().contains_key(&path))
                                })
                            });
                        let tool_requires_approval = !failed_preview
                            && (review_edit || require_tool_approval || tool_requires_confirmation(&name));

                        if tool_requires_approval && self.ledger.denied_call.is_none() {
                            self.set_tool_call_status(
                                &id,
                                ToolStatus::WaitingApproval,
                                stream_delta_tx,
                            );
                        }
                        let mut grant = None;
                        let approved = if self.ledger.denied_call.is_some() {
                            false
                        } else if tool_requires_approval {
                            let preview = proposal.as_ref().and_then(|result| result.as_ref().ok())
                                .and_then(|writes| writes.first()?.separated_preview());
                            if let Some(diff) = &preview {
                                emit_stream_update(stream_delta_tx, ConversationStreamUpdate::TranscriptLine(diff.clone()));
                            }
                            grant = self.request_tool_approval(call, &files, preview, review, stream_delta_tx).await;
                            grant.is_some()
                        } else {
                            true
                        };

                        if approved && !failed_preview {
                            self.set_tool_call_status(&id, ToolStatus::Executing, stream_delta_tx);
                        } else {
                            self.set_tool_call_status(&id, ToolStatus::Cancelled, stream_delta_tx);
                        }

                        if !approved {
                            if matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. }) {
                                self.ledger.denied_call.get_or_insert_with(|| id.clone());
                            }
                            let denial = render_tool_denied_message(&name);
                            self.push_tool_result_block(
                                StreamBlock::ToolResult {
                                    evidence: None,
                                    tool_call_id: id.clone(),
                                    output: denial.clone(),
                                    is_error: true,
                                },
                                stream_delta_tx,
                            );
                            emit_text_update(stream_delta_tx, denial.to_string());
                            self.refuse_call(&mut round, id, &name, &input, &denial);
                            continue;
                        }

                        let (proposal, proposal_error) = match proposal.transpose() {
                            Ok(writes) => (writes.map(std::sync::Arc::new), None),
                            Err(error) => (None, Some(error)),
                        };
                        let mut conflict = proposal.as_ref().and_then(|writes| {
                            self.ledger
                                .check_before_dispatch(&self.tool_operator, writes)
                                .err()
                        });
                        let command = if call.name() == "run_command"
                            && let Some(task) = checks.as_ref()
                        {
                            match self
                                .ledger
                                .command_snapshot(&self.tool_operator, task.baseline())
                            {
                                Ok(files) => Some(files),
                                Err(error) => {
                                    conflict = Some(error);
                                    None
                                }
                            }
                        } else {
                            None
                        };
                        let undo_snapshot = self.capture_undo_snapshot(&name, &input);

                        let mut produced = Produced::default();
                        let refused_edit = proposal_error.is_some();
                        let mut result = if let Some(error) = conflict {
                            write_failure = Some(error.to_string());
                            Err(error)
                        } else if let Some(error) = proposal_error {
                            Err(error)
                        } else {
                            self.execute_proposal(
                                &mut produced,
                                (call, grant),
                                tool_timeout,
                                stream_delta_tx,
                                proposal.clone(),
                                files,
                            )
                            .await
                        };

                        if let Err(error) = &result
                            && (error.is::<crate::tools::pulse_ledger::WriteConflict>() || error.is::<UnknownWrite>())
                        {
                            unknown_write = error.is::<UnknownWrite>();
                            write_failure = Some(error.to_string());
                        }
                        PostHookFailure::separate(&mut result, &mut hook_notices);
                        if track_read && name == "read_file"
                            && let Ok(output) = &result
                        {
                            self.ledger.delivered_read(
                                &self.tool_operator,
                                rounds,
                                call.input(),
                                output,
                            );
                        }
                        if result.is_ok()
                            && let Some(proposal) = proposal
                            && let Err(error) = self.record_tool_writes(
                                &id,
                                proposal,
                                command,
                                checks.as_deref_mut(),
                            )
                        {
                            // Close this call with its readback error before ending the turn.
                            write_failure = Some(error.to_string());
                            result = Err(error);
                        }
                        if result.is_ok()
                            && let Some(cp) = undo_snapshot
                        {
                            self.push_undo_checkpoint(cp);
                        }

                        let mut completed = CompletedToolCall::new(&id,&name,&input,result,produced);
                        if name == "edit_file" && (refused_edit || completed.result.is_ok())
                            && let Some(checks) = checks.as_deref_mut()
                        {
                            completed.rename_notice = checks.edit_feedback(
                                &self.tool_operator, &mut self.ledger, &id, &input, completed.result.as_deref().map_err(ToString::to_string),
                            );
                        }
                        if let Some(file) = self.complete_call(completed, &mut round, stream_delta_tx) {
                            self.ledger.delivered_page(rounds, file);
                        }
                    }
                }
            }
            self.api_messages.push(round.message());
            self.round = round;
            self.count_results();
            for notice in &hook_notices {
                emit_stream_update(
                    stream_delta_tx,
                    ConversationStreamUpdate::TranscriptLine(notice.clone()),
                );
            }
            if let Some(message) = write_failure.or_else(|| hook_notices.into_iter().next()) {
                self.last_turn_tokens = turn_tokens;
                self.finish_turn_doc(
                    PulseOutcome::Failed {
                        message: message.clone(),
                    },
                    turn_tokens,
                );
                anyhow::bail!(message);
            }
            if let Some(id) = &self.ledger.denied_call {
                let message = format!("Approval denied for call {id}");
                self.last_turn_tokens = turn_tokens;
                self.finish_turn_doc(PulseOutcome::Failed { message }, turn_tokens);
                return Ok(String::new());
            }
            // A cancelled turn records the settled write before it stops. Validation is new work.
            self.unless_cancelled().await;
            if let Some(state) = checks.as_deref_mut()
                && let Some(notice) = state
                    .validation_feedback(self.tool_operator.working_dir(), &self.ledger)
                    .await?
            {
                self.push_feedback(notice);
                if let Some(notice) = state.moved_assertion(&self.tool_operator) {
                    self.push_feedback(notice);
                }
            }
            if rounds == 1
                && admitted_history
                && !retrying
                && !self.round.has_edit_call()
                && let Some(state) = checks.as_ref()
                && let Some(notice) = state.assertion_notice(&self.tool_operator)
            {
                self.push_feedback(notice);
            }
            // Settle the whole response, including any later refusal, before
            // handing this revision to the loop for validation.
            if checks.as_ref().is_some_and(|state| state.ready()) {
                self.last_turn_tokens = turn_tokens;
                self.finish_turn_doc(PulseOutcome::Completed, turn_tokens);
                return Ok(String::new());
            }
            if admitted_history {
                count_reads = matches!(
                    turn_tool_policy,
                    PulseToolPolicy::EditLoop { read_only: false }
                );
                if count_reads && self.round.has_edit_call() {
                    self.ledger.visible_rereads = 0;
                }
                if self.round_made_progress() {
                    rounds_without_progress = 0;
                } else {
                    rounds_without_progress += 1;
                    if rounds_without_progress == 2 {
                        // The loop warning still precedes the final round after an earlier reminder.
                        self.push_recovery(checks.as_deref(), blocked_read, repeat_instruction);
                        if count_reads {
                            self.ledger.visible_rereads = REMIND_AT;
                        }
                    } else if rounds_without_progress > 2 {
                        let message =
                            render_repeated_tool_guard_message(&last_assistant_text_for_history);
                        return Err(self.fail(anyhow::anyhow!(message), turn_tokens));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_tool_error(
    stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    tool_name: &str,
    clarification: &str,
    tool_use_id: String,
    use_structured_round: bool,
    max_tool_result_history_chars: usize,
    tool_result_blocks: &mut Vec<ContentBlock>,
    text_protocol_tool_results: &mut Vec<String>,
) {
    emit_text_update(stream_delta_tx, clarification.to_string());
    if use_structured_round {
        let history_content = truncate_for_history(clarification, max_tool_result_history_chars);
        tool_result_blocks.push(ContentBlock::ToolResult {
            tool_use_id,
            content: history_content,
            is_error: true,
        });
    } else {
        let rendered = format!("tool_error {tool_name}:\n{clarification}");
        text_protocol_tool_results.push(truncate_for_history(
            &rendered,
            max_tool_result_history_chars,
        ));
    }
}

fn accumulate_usage_envelope(turn_tokens: &mut PulseTokens, usage: Option<&TokenUsageEnvelope>) {
    let Some(usage) = usage else {
        return;
    };

    turn_tokens.input = turn_tokens.input.saturating_add(usage.input);
    turn_tokens.output = turn_tokens.output.saturating_add(usage.output);
    turn_tokens.estimated = turn_tokens.estimated || usage.estimated;
    turn_tokens.cache_creation_input_tokens = turn_tokens
        .cache_creation_input_tokens
        .saturating_add(usage.cache_creation_input);
    turn_tokens.cache_read_input_tokens = turn_tokens
        .cache_read_input_tokens
        .saturating_add(usage.cache_read_input);
}

fn parse_runtime_timestamp(value: &str) -> Option<UtcTimestamp> {
    value.parse().ok()
}
