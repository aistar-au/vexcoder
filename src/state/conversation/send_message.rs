use super::super::stream_block::{StreamBlock, ToolStatus};
use super::calls::{CorrectionBudget, RoundCalls};
use super::core::{CompletedToolCall, emit_server_metadata_update};
use super::{
    ConversationManager, ConversationStreamUpdate, PulseToolPolicy, history::*, streaming::*,
    tools::*,
};
use crate::runtime::json_handoff::CallRecovery;
use crate::runtime::policy::{RuntimeCorePolicy, default_runtime_policy};
use crate::runtime::task_document::PulseOutcome;
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::{RuntimeSignal, TokenUsageEnvelope};
use crate::tools::pulse_ledger::clear_pulse_ledger;
use crate::types::{ApiMessage, Content, ContentBlock};
use crate::usage::PulseTokens;
use anyhow::Result;
use futures::StreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use tokio::sync::mpsc;

impl ConversationManager {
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
        clear_pulse_ledger();
        if !matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. }) {
            self.ledger = Default::default();
        }
        let original_user_input = content.clone();
        self.ensure_task_doc();
        self.begin_turn_doc(content.clone(), turn_tool_policy);
        let cache_hint = self.shared_prefix_cache_hint(shared_prefix_context.as_deref());
        self.push_user_message(content, cache_hint);
        if let Some(response) = builtin_supported_git_tools_response(&original_user_input) {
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
        let mut correction_budget = CorrectionBudget::default();
        let mut broken_written = false;
        let mut cut_call = false;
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
        let mut repeated_read_only_rounds = 0usize;
        let mut repeated_mutating_rounds = 0usize;
        let mut repeated_round_nudge_used = false;
        let mut final_answer_attempted = false;
        let mut last_assistant_text_for_history = String::new();
        let mut turn_tokens = PulseTokens::default();
        let mut overflow_retry_count = 0usize;
        let mut preserve_current_user_on_overflow = false;
        let retrying = self.ledger.retrying();
        if !retrying {
            self.condense_old_tool_results(history_keep_turns);
        }

        let ctx_window = self.client.context_window_tokens();
        if !retrying
            && let Some((before, after, _heuristic_content)) =
                self.run_proactive_compaction(ctx_window, requires_tool_evidence)
        {
            preserve_current_user_on_overflow = true;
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
            if retrying {
                anyhow::ensure!(
                    self.api_messages.len() <= limits.max_api_messages,
                    "Retry exceeds history budget"
                );
            } else {
                turn_user_anchor_index = self.prune_message_history_preserving(
                    limits.max_api_messages,
                    turn_user_anchor_index,
                );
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

            let mut stream = match self.client.create_stream(&self.api_messages).await {
                Ok(s) => {
                    overflow_retry_count = 0;
                    s
                }
                Err(e)
                    if !retrying
                        && overflow_retry_count < 3
                        && crate::api::client::is_context_overflow(&e.to_string()) =>
                {
                    let keep_messages = match overflow_retry_count {
                        0 => 4,
                        1 => 2,
                        _ => 1,
                    };
                    let before = self.api_messages.len();
                    if preserve_current_user_on_overflow {
                        turn_user_anchor_index = self.compact_for_context_overflow_preserving(
                            keep_messages,
                            turn_user_anchor_index,
                        );
                    } else {
                        let _ = self.compact_for_context_overflow_preserving(
                            keep_messages,
                            self.api_messages.len(),
                        );
                    }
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
            let mut assistant_text = String::new();
            let mut tool_use_blocks = Vec::new();
            let mut calls = RoundCalls::default();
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
                    } => {
                        completed_tool_call_ids.insert(tool_call_id.clone());
                        self.apply_doc_delta(signal);
                        self.push_tool_result_block(
                            StreamBlock::ToolResult {
                                evidence,
                                tool_call_id,
                                output,
                                is_error: false,
                            },
                            stream_delta_tx,
                        );
                    }
                    RuntimeSignal::ToolCallFailed {
                        evidence,
                        tool_call_id,
                        output,
                        ..
                    } => {
                        completed_tool_call_ids.insert(tool_call_id.clone());
                        self.apply_doc_delta(signal);
                        self.push_tool_result_block(
                            StreamBlock::ToolResult {
                                evidence,
                                tool_call_id,
                                output,
                                is_error: true,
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
                        let correction = match envelope.recovery {
                            Some(CallRecovery::BrokenWritten) if !broken_written => {
                                broken_written = true;
                                Some(
                                    "That tool call was incomplete or not valid, so it did not run. Send it again.",
                                )
                            }
                            Some(CallRecovery::Cut {
                                edit: true,
                                ref rename,
                            }) if matches!(
                                turn_tool_policy,
                                PulseToolPolicy::EditLoop { read_only: false }
                            ) && checks.is_some()
                                && !final_answer_attempted =>
                            {
                                // No calls ran. The edit loop counts this attempt.
                                if let Some(state) = checks.as_deref_mut() {
                                    state.cut_rename(rename.as_ref());
                                }
                                accumulate_usage_envelope(&mut turn_tokens, stream_usage.as_ref());
                                let error = crate::runtime::edit_loop::CutOffEdit;
                                self.finish_turn_doc(
                                    PulseOutcome::Failed {
                                        message: error.to_string(),
                                    },
                                    turn_tokens,
                                );
                                return Err(error.into());
                            }
                            Some(CallRecovery::Cut { .. }) if !cut_call => {
                                cut_call = true;
                                Some(
                                    "The output limit cut the tool call before it ran. Send a complete, smaller call.",
                                )
                            }
                            _ => None,
                        };
                        if let Some(prompt) = correction
                            && tool_use_blocks.is_empty()
                            && !final_answer_attempted
                        {
                            recovery = Some(prompt);
                            break;
                        }
                        let failure = match envelope.recovery {
                            Some(CallRecovery::BrokenWritten) => super::StreamFailure {
                               code, message:"The written tool call was invalid again. Check the server's chat template for this model.".into(),
                            },
                            Some(CallRecovery::Cut { .. }) => super::StreamFailure {
                               code:"incomplete_tool_call".into(), message:"The output limit interrupted another call. No call ran.".into(),
                            },
                            _ => super::StreamFailure {code,message},
                        };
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

            accumulate_usage_envelope(&mut turn_tokens, stream_usage.as_ref());
            tool_use_blocks.retain(|block| {
                if let ContentBlock::ToolUse { id, .. } = block {
                    !completed_tool_call_ids.contains(id)
                } else {
                    true
                }
            });

            if let Some(prompt) = recovery {
                self.api_messages.push(ApiMessage {
                    role: "assistant".into(),
                    content: Content::Text(assistant_text),
                    cache_hint: None,
                });
                self.api_messages.push(ApiMessage {
                    role: "user".into(),
                    content: Content::Text(prompt.into()),
                    cache_hint: None,
                });
                continue;
            }
            if let Some(message) = calls.correction_failed(&tool_use_blocks, &mut correction_budget)
            {
                for block in &tool_use_blocks {
                    if let ContentBlock::ToolUse { id, .. } = block {
                        self.set_tool_call_status(id, ToolStatus::Cancelled, stream_delta_tx);
                        self.push_tool_result_block(
                            StreamBlock::ToolResult {
                                evidence: None,
                                tool_call_id: id.clone(),
                                output: calls
                                    .checked(id)
                                    .err()
                                    .unwrap_or("The correction failed before dispatch")
                                    .to_owned(),
                                is_error: true,
                            },
                            stream_delta_tx,
                        );
                    }
                }
                self.finish_turn_doc(
                    PulseOutcome::Failed {
                        message: message.clone(),
                    },
                    turn_tokens,
                );
                anyhow::bail!(message);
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
                if is_read_only_tool_round(&tool_use_blocks) {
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
                calls.model_ids(&mut assistant_content_blocks)?;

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
                    let mut skipped = tool_use_blocks
                        .iter()
                        .filter_map(|block| match block {
                            ContentBlock::ToolUse { id, .. } => Some(ContentBlock::ToolResult {
                                tool_use_id: id.clone(),
                                content: "Not run. The same call was already answered.".into(),
                                is_error: true,
                            }),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    calls.model_ids(&mut skipped)?;
                    self.api_messages.push(ApiMessage {
                        role: "user".into(),
                        content: Content::Blocks(skipped),
                        cache_hint: None,
                    });
                }
                self.api_messages.push(ApiMessage {
                    role: "user".to_string(),
                    content: Content::Text(
                        core_policy.repeated_tool_round_instruction().to_string(),
                    ),
                    cache_hint: None,
                });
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

            let mut write_failure = None;
            let mut tool_result_blocks = Vec::new();
            let mut text_protocol_tool_results = Vec::new();
            if should_parallelize_tool_round(&tool_use_blocks, require_tool_approval)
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

                for completed in completed_calls {
                    let CompletedToolCall {
                        id,
                        name,
                        input,
                        result,
                    } = completed;
                    if name == "read_file"
                        && let Ok(output) = &result
                    {
                        self.ledger
                            .delivered_read(&self.tool_operator, rounds, &input, output);
                    }

                    let final_status = if result.is_err() {
                        ToolStatus::Error
                    } else {
                        ToolStatus::Complete
                    };
                    self.set_tool_call_status(&id, final_status, stream_delta_tx);

                    let output_for_stream = result
                        .as_ref()
                        .map_or_else(|e| e.to_string(), ToString::to_string);
                    self.push_tool_result_block(
                        StreamBlock::ToolResult {
                            evidence: None,
                            tool_call_id: id.clone(),
                            output: output_for_stream,
                            is_error: result.is_err(),
                        },
                        stream_delta_tx,
                    );

                    let history_content = truncate_for_history(
                        &self.format_tool_result_for_history(&name, &input, &result),
                        limits.max_tool_result_history_chars,
                    );
                    if use_structured_round {
                        tool_result_blocks.push(ContentBlock::ToolResult {
                            tool_use_id: id,
                            content: history_content,
                            is_error: result.is_err(),
                        });
                    } else {
                        let rendered = result.as_ref().map_or_else(
                            |_| format!("tool_error {name}:\n{history_content}"),
                            |_| format!("tool_result {name}:\n{history_content}"),
                        );
                        text_protocol_tool_results.push(truncate_for_history(
                            &rendered,
                            limits.max_tool_result_history_chars,
                        ));
                    }
                }
            } else {
                for block in tool_use_blocks {
                    if let ContentBlock::ToolUse {
                        id, name, input, ..
                    } = block
                    {
                        let checked = if write_failure.is_some() {
                            Err("Call skipped after a write conflict.")
                        } else {
                            calls.checked(&id)
                        };
                        let call = match checked {
                            Ok(call) => call,
                            Err(reason) => {
                                let notice = checks
                                    .as_deref_mut()
                                    .filter(|_| name == "edit_file" && write_failure.is_none())
                                    .and_then(|state| {
                                        state.edit_feedback(&self.ledger, &input, reason)
                                    });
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
                                emit_tool_error(
                                    stream_delta_tx,
                                    &name,
                                    reason,
                                    id,
                                    use_structured_round,
                                    limits.max_tool_result_history_chars,
                                    &mut tool_result_blocks,
                                    &mut text_protocol_tool_results,
                                );
                                continue;
                            }
                        };

                        let guard = if matches!(
                            turn_tool_policy,
                            PulseToolPolicy::EditLoop { read_only: true }
                        ) && !crate::api::client::is_readonly_tool(&name)
                        {
                            Some(format!("{name} is unavailable during a read-only task"))
                        } else if retrying {
                            self.ledger.retry_guard(
                                &self.tool_operator,
                                rounds,
                                call.name(),
                                call.input(),
                            )
                        } else {
                            mutating_tool_read_only_conflict_prompt(&original_user_input, &name)
                                .or_else(|| {
                                    tests_only_mutation_conflict_prompt(
                                        turn_tool_policy,
                                        &name,
                                        &input,
                                    )
                                })
                        };
                        if let Some(read_only_guard) = guard {
                            let read_only_guard = checks
                                .as_deref_mut()
                                .filter(|_| name == "edit_file")
                                .and_then(|state| {
                                    state.edit_feedback(&self.ledger, &input, &read_only_guard)
                                })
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
                            emit_tool_error(
                                stream_delta_tx,
                                &name,
                                &read_only_guard,
                                id,
                                use_structured_round,
                                limits.max_tool_result_history_chars,
                                &mut tool_result_blocks,
                                &mut text_protocol_tool_results,
                            );
                            continue;
                        }

                        let mut proposal =
                            matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. }).then(
                                || {
                                    crate::tools::pulse_ledger::PulseLedger::proposal(
                                        &self.tool_operator,
                                        call.name(),
                                        call.input(),
                                    )
                                },
                            );
                        let failed_preview = match (checks.as_ref(), proposal.as_ref()) {
                            (Some(state), Some(Ok(writes)))
                                if self.ledger.denied_call.is_none() =>
                            {
                                match state.rename_refusal(
                                    &self.tool_operator,
                                    &self.ledger,
                                    writes,
                                ) {
                                    Ok(None) => false,
                                    Ok(Some(reason)) => {
                                        proposal = Some(Err(anyhow::anyhow!(reason)));
                                        true
                                    }
                                    Err(error) => {
                                        write_failure = Some(error.to_string());
                                        proposal = Some(Err(error));
                                        true
                                    }
                                }
                            }
                            (Some(state), Some(Err(_))) => {
                                ["path", "old_path", "new_path"].iter().any(|key| {
                                    input[*key]
                                        .as_str()
                                        .is_some_and(|path| state.baseline().contains_key(path))
                                })
                            }
                            _ => false,
                        };
                        let tool_requires_approval = !failed_preview
                            && (require_tool_approval || tool_requires_confirmation(&name));

                        if tool_requires_approval && self.ledger.denied_call.is_none() {
                            self.set_tool_call_status(
                                &id,
                                ToolStatus::WaitingApproval,
                                stream_delta_tx,
                            );
                        }
                        let approved = if self.ledger.denied_call.is_some() {
                            false
                        } else if tool_requires_approval {
                            self.request_tool_approval(call, stream_delta_tx).await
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
                            emit_tool_error(
                                stream_delta_tx,
                                &name,
                                &denial,
                                id,
                                use_structured_round,
                                limits.max_tool_result_history_chars,
                                &mut tool_result_blocks,
                                &mut text_protocol_tool_results,
                            );
                            continue;
                        }

                        let (proposal, proposal_error) = match proposal.transpose() {
                            Ok(writes) => (writes.map(std::sync::Arc::new), None),
                            Err(error) => (None, Some(error)),
                        };
                        let conflict = proposal.as_ref().and_then(|writes| {
                            self.ledger
                                .check_before_dispatch(&self.tool_operator, writes)
                                .err()
                        });
                        let command = if call.name() == "run_command"
                            && let Some(task) = checks.as_ref()
                        {
                            Some(
                                self.ledger
                                    .command_snapshot(&self.tool_operator, task.baseline())?,
                            )
                        } else {
                            None
                        };
                        let undo_snapshot = self.capture_undo_snapshot(&name, &input);

                        let mut evidence = None;
                        let refused_edit = proposal_error.is_some();
                        let result = if let Some(error) = conflict {
                            write_failure = Some(error.to_string());
                            Err(error)
                        } else if let Some(error) = proposal_error {
                            Err(error)
                        } else {
                            self.execute_approved(
                                &mut evidence,
                                call,
                                tool_timeout,
                                stream_delta_tx,
                                proposal.clone(),
                            )
                            .await
                        };

                        if let Err(error) = &result
                            && error.is::<crate::tools::pulse_ledger::WriteConflict>()
                        {
                            write_failure = Some(error.to_string());
                        }
                        if let Err(error) = &result
                            && let Some(post) = error.downcast_ref::<PostHookFailure>()
                            && matches!(turn_tool_policy, PulseToolPolicy::EditLoop { .. })
                        {
                            let message = format!("{error:#}");
                            self.set_tool_call_status(&id, ToolStatus::Complete, stream_delta_tx);
                            self.push_tool_result_block(
                                StreamBlock::ToolResult {
                                    evidence,
                                    tool_call_id: id,
                                    output: post.output.clone(),
                                    is_error: false,
                                },
                                stream_delta_tx,
                            );
                            emit_stream_update(
                                stream_delta_tx,
                                ConversationStreamUpdate::TranscriptLine(message.clone()),
                            );
                            self.finish_turn_doc(
                                PulseOutcome::Failed {
                                    message: message.clone(),
                                },
                                turn_tokens,
                            );
                            anyhow::bail!(message);
                        }
                        if name == "read_file"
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
                        {
                            let writes = match command {
                                Some(files) => {
                                    self.ledger.command_changes(&self.tool_operator, files)?
                                }
                                None => std::sync::Arc::try_unwrap(proposal)
                                    .map_err(|_| anyhow::anyhow!("Write still in progress"))?,
                            };
                            if !writes.is_empty() {
                                self.ledger.record(&self.tool_operator, &id, writes)?;
                                if let Some(checks) = checks.as_deref_mut() {
                                    crate::runtime::EditLoop::check_after_write(
                                        checks,
                                        &self.ledger,
                                        self.tool_operator.working_dir(),
                                    )?;
                                }
                            }
                        }
                        if result.is_ok()
                            && let Some(cp) = undo_snapshot
                        {
                            self.push_undo_checkpoint(cp);
                        }

                        let final_status = if result.is_err() {
                            ToolStatus::Error
                        } else {
                            ToolStatus::Complete
                        };
                        self.set_tool_call_status(&id, final_status, stream_delta_tx);

                        let output = result
                            .as_ref()
                            .map_or_else(|e| e.to_string(), ToString::to_string);
                        let notice = checks
                            .as_deref_mut()
                            .filter(|_| {
                                name == "edit_file"
                                    && (refused_edit || result.is_ok())
                                    && write_failure.is_none()
                            })
                            .and_then(|state| state.edit_feedback(&self.ledger, &input, &output));
                        let output_for_stream = notice.clone().unwrap_or(output);
                        self.push_tool_result_block(
                            StreamBlock::ToolResult {
                                evidence,
                                tool_call_id: id.clone(),
                                output: output_for_stream,
                                is_error: result.is_err(),
                            },
                            stream_delta_tx,
                        );

                        let history_content = truncate_for_history(
                            &notice.unwrap_or_else(|| {
                                self.format_tool_result_for_history(&name, &input, &result)
                            }),
                            limits.max_tool_result_history_chars,
                        );
                        if use_structured_round {
                            tool_result_blocks.push(ContentBlock::ToolResult {
                                tool_use_id: id,
                                content: history_content,
                                is_error: result.is_err(),
                            });
                        } else {
                            let rendered = result.as_ref().map_or_else(
                                |_| format!("tool_error {name}:\n{history_content}"),
                                |_| format!("tool_result {name}:\n{history_content}"),
                            );
                            text_protocol_tool_results.push(truncate_for_history(
                                &rendered,
                                limits.max_tool_result_history_chars,
                            ));
                        }
                    }
                }
            }

            if use_structured_round {
                calls.model_ids(&mut tool_result_blocks)?;
                self.api_messages.push(ApiMessage {
                    role: "user".to_string(),
                    content: Content::Blocks(tool_result_blocks),
                    cache_hint: None,
                });
            } else {
                self.api_messages.push(ApiMessage {
                    role: "user".to_string(),
                    content: Content::Text(text_protocol_tool_results.join("\n\n")),
                    cache_hint: None,
                });
            }
            if let Some(message) = write_failure {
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
            // Settle the whole response, including any later refusal, before
            // handing this revision to the loop for validation.
            if checks.as_ref().is_some_and(|state| state.ready()) {
                self.last_turn_tokens = turn_tokens;
                self.finish_turn_doc(PulseOutcome::Completed, turn_tokens);
                return Ok(String::new());
            }
        }
    }
}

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
