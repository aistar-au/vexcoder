use super::super::stream_block::{StreamBlock, ToolStatus};
use super::core::{CompletedToolCall, emit_server_metadata_update};
use super::cut_call::CutCall;
use super::refused_call::{broken_arguments, refused_tools, with_missing_path, wrong_again};
use super::{
    ConversationManager, ConversationStreamUpdate, PulseToolPolicy, history::*, streaming::*,
    tools::*,
};
use crate::runtime::json_handoff::{UNTYPED_CALL_ID, WRITTEN_CALL_ID};
use crate::runtime::policy::{RuntimeCorePolicy, default_runtime_policy};
use crate::runtime::task_document::PulseOutcome;
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::{PulseError, RuntimeSignal, TokenUsageEnvelope};
use crate::tools::pulse_ledger::clear_pulse_ledger;
use crate::types::{ApiMessage, Content, ContentBlock};
use crate::usage::PulseTokens;
use anyhow::Result;
use futures::StreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use tokio::sync::mpsc;

/// Holds one fragment of each call back, so the last one goes out together with the arguments.
fn next_fragment(
    mut signal: RuntimeSignal,
    held: &mut HashMap<String, RuntimeSignal>,
) -> Option<RuntimeSignal> {
    if let RuntimeSignal::ToolCallArgumentsDelta {
        tool_call_id,
        delta,
        arguments,
        invalid_json,
        ..
    } = &mut signal
    {
        let id = tool_call_id.clone();
        if arguments.is_none() && !*invalid_json {
            return held.insert(id, signal);
        }
        // The event with the arguments has no text of its own.
        if let Some(RuntimeSignal::ToolCallArgumentsDelta { delta: last, .. }) = held.remove(&id) {
            *delta = last;
        }
    }
    Some(signal)
}

impl ConversationManager {
    pub async fn send_message_with_policy(
        &mut self,
        content: String,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
        turn_tool_policy: PulseToolPolicy,
        shared_prefix_context: Option<String>,
    ) -> Result<String> {
        self.last_turn_tokens = PulseTokens::default();
        self.own_texts = 0;
        clear_pulse_ledger();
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
            self.say(&response, stream_delta_tx);
            self.finish_turn_doc(PulseOutcome::Completed, PulseTokens::default());
            return Ok(response);
        }
        let mut turn_user_anchor_index = self.api_messages.len().saturating_sub(1);

        let core_policy = default_runtime_policy();
        let use_structured_tool_protocol = self.client.supports_structured_tool_protocol();
        let requires_tool_evidence =
            core_policy.request_requires_tool_evidence(&original_user_input);
        let limits = resolve_history_limits(self.client.is_local_endpoint());
        let tool_timeout = resolve_tool_timeout(self.client.is_local_endpoint());
        let max_tool_rounds = resolve_max_tool_rounds(self.client.is_local_endpoint());
        let require_tool_approval = tool_approval_enabled(self.client.is_local_endpoint());
        let mut rounds = 0usize;
        let mut forced_tool_retry_count = 0usize;
        let mut saw_any_tool_round = false;
        let mut rounds_without_progress = 0usize;
        let mut final_answer_attempted = false;
        let mut last_read_file_anchor: Option<(String, Option<u64>)> = None;
        let mut last_assistant_text_for_history = String::new();
        let mut turn_tokens = PulseTokens::default();
        let mut cut_call: Option<CutCall> = None;
        let mut refused_before = HashSet::new();

        self.client.refresh_window().await;
        let ctx_window = self.client.budget().window;
        if let Some((before, after, _heuristic_content)) = self.run_proactive_compaction(ctx_window)
        {
            turn_user_anchor_index = self.api_messages.len().saturating_sub(1);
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
            self.advance_round_start();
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
                    if let Some(guard_line) = msg.lines().find(|l| l.starts_with("[loop guard]")) {
                        let line = guard_line.to_string();
                        self.publish(RuntimeSignal::TranscriptLine { line }, stream_delta_tx);
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(guard_line.to_string()),
                        );
                    }
                    self.finish_turn_doc(PulseOutcome::MaxTurnsReached, PulseTokens::default());
                    return Ok(msg);
                }
            }

            let retry = cut_call.as_ref().filter(|cut| cut.round + 1 == rounds);
            let wanted_output = retry.map_or(0, |cut| cut.limit * 2);
            let (mut stream, counted_prompt, reply_limit) = loop {
                let admitted = match self.admit_request(turn_user_anchor_index, wanted_output) {
                    Ok(admitted) => admitted,
                    Err(error) => {
                        return Err(self.fail(error, turn_tokens));
                    }
                };
                turn_user_anchor_index = admitted.question;
                if let Some((messages_before, messages_after)) = admitted.cut {
                    let summary = format!(
                        "removed {} of {messages_before} messages to fit the window",
                        messages_before - messages_after
                    );
                    emit_stream_update(
                        stream_delta_tx,
                        ConversationStreamUpdate::ContextCompacted {
                            messages_before,
                            messages_after,
                            summary,
                        },
                    );
                }
                let reply_limit = self.client.reply_limit(admitted.prompt, wanted_output);
                if let Some(cut) = retry {
                    self.ask_for_cut_call_again(cut, reply_limit);
                }
                let request = self
                    .client
                    .create_stream_limited(&self.api_messages, reply_limit);
                match request.await {
                    Ok(stream) => break (stream, admitted.counted, reply_limit),
                    Err(error) if crate::api::client::is_context_refusal(&error) => {
                        self.learn_from_refusal(&error, admitted.counted);
                    }
                    Err(error) => {
                        let message = format!("{error:#}");
                        self.finish_turn_doc(PulseOutcome::Failed { message }, turn_tokens);
                        return Err(error);
                    }
                }
            };
            let mut assistant_text = String::new();
            let mut tool_use_blocks = Vec::new();
            let mut tool_use_positions: HashMap<String, usize> = HashMap::new();
            let mut pending_tool_block_indices = VecDeque::new();
            let mut tool_block_indices: HashMap<String, usize> = HashMap::new();
            let mut block_tool_call_ids: HashMap<usize, String> = HashMap::new();
            let mut completed_tool_call_ids = HashSet::new();
            let mut untyped_calls = HashSet::new();
            let mut broken_calls = HashSet::new();
            let mut stream_usage = None;
            let mut incomplete_response = false;
            let mut limit_reached = false;
            let mut stream_error = None;
            let mut saw_native_tool_call_block = false;
            let mut held_fragments = HashMap::new();
            while let Some(signal_outcome) = stream.next().await {
                let signal = match signal_outcome {
                    Ok(envelope) => envelope.signal,
                    Err(error) => {
                        return Err(self.fail(error, turn_tokens));
                    }
                };

                match signal.clone() {
                    RuntimeSignal::PulseStart { .. } => {}
                    RuntimeSignal::TranscriptLine { line } => {
                        self.publish(signal, stream_delta_tx);
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(line),
                        );
                    }
                    RuntimeSignal::TranscriptBlockStart { index, block } => match &block {
                        StreamBlock::Thinking { .. } | StreamBlock::FinalText { .. } => {
                            self.upsert_turn_block(index, block, stream_delta_tx);
                        }
                        StreamBlock::ToolCall { id, .. } => {
                            if !id.starts_with(WRITTEN_CALL_ID) {
                                saw_native_tool_call_block = true;
                            }
                            let untyped = id.starts_with(UNTYPED_CALL_ID);
                            pending_tool_block_indices.push_back((index, untyped));
                        }
                        StreamBlock::ToolResult { .. } => {
                            self.emit_stream_block_start_update(index, block, stream_delta_tx);
                        }
                    },
                    RuntimeSignal::TranscriptBlockDelta { index, delta } => {
                        if block_tool_call_ids.contains_key(&index) {
                            self.publish(signal, stream_delta_tx);
                            continue;
                        }
                        let appended = self.append_text_delta(index, &delta, stream_delta_tx);
                        assistant_text.push_str(&appended);
                    }
                    RuntimeSignal::TranscriptBlockComplete { index } => {
                        // A text that was too large closes without its arguments.
                        let call = block_tool_call_ids.get(&index);
                        if let Some(mut last) = call.and_then(|id| held_fragments.remove(id)) {
                            if let RuntimeSignal::ToolCallArgumentsDelta { invalid_json, .. } =
                                &mut last
                            {
                                *invalid_json = true;
                            }
                            self.publish(last, stream_delta_tx);
                        }
                        self.publish(signal, stream_delta_tx);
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
                        self.publish(signal, stream_delta_tx);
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

                        if let Some((index, untyped)) = pending_tool_block_indices.pop_front() {
                            if untyped {
                                untyped_calls.insert(tool_call_id.clone());
                            }
                            tool_block_indices.insert(tool_call_id.clone(), index);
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

                        let position = *tool_use_positions
                            .entry(tool_call_id.clone())
                            .or_insert_with(|| {
                                tool_use_blocks.push(ContentBlock::ToolUse {
                                    id: tool_call_id.clone(),
                                    name: tool_name.clone(),
                                    input: arguments.clone(),
                                    metadata: None,
                                });
                                tool_use_blocks.len().saturating_sub(1)
                            });
                        tool_use_blocks[position] = ContentBlock::ToolUse {
                            id: tool_call_id,
                            name: tool_name,
                            input: arguments,
                            metadata: None,
                        };
                        self.publish(signal, stream_delta_tx);
                    }
                    RuntimeSignal::ToolCallArgumentsDelta {
                        tool_call_id,
                        tool_name,
                        delta,
                        arguments,
                        invalid_json,
                        ..
                    } => {
                        if invalid_json {
                            broken_calls.insert(tool_call_id.clone());
                        }
                        let tool_name_for_ui = tool_name.clone();

                        if let Some(position) = tool_use_positions.get(&tool_call_id).copied()
                            && let Some(ContentBlock::ToolUse { name, .. }) =
                                tool_use_blocks.get_mut(position)
                            && let Some(tool_name) = tool_name
                        {
                            *name = tool_name;
                        }

                        if let Some(arguments) = arguments.as_ref()
                            && let Some(position) = tool_use_positions.get(&tool_call_id).copied()
                            && let Some(ContentBlock::ToolUse { input, .. }) =
                                tool_use_blocks.get_mut(position)
                        {
                            *input = arguments.clone();
                        }

                        if let Some(index) = tool_block_indices.get(&tool_call_id).copied() {
                            emit_stream_update(
                                stream_delta_tx,
                                ConversationStreamUpdate::BlockDelta { index, delta },
                            );
                        }
                        if let Some(arguments) = arguments {
                            emit_stream_update(
                                stream_delta_tx,
                                ConversationStreamUpdate::ToolCallArgumentsUpdated {
                                    tool_call_id,
                                    tool_name: tool_name_for_ui,
                                    arguments,
                                },
                            );
                        }
                        if let Some(signal) = next_fragment(signal, &mut held_fragments) {
                            self.publish(signal, stream_delta_tx);
                        }
                    }
                    RuntimeSignal::ToolCallCompleted {
                        evidence,
                        tool_call_id,
                        output,
                        ..
                    } => {
                        completed_tool_call_ids.insert(tool_call_id.clone());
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
                        incomplete_response |= metadata.refusal.is_some()
                            || metadata.finish_reason.as_deref().is_some_and(|reason| {
                                !matches!(reason, "tool_calls" | "function_call" | "stop")
                            })
                            || metadata.stop_reason.as_deref().is_some_and(|reason| {
                                !matches!(reason, "tool_use" | "end_turn" | "stop_sequence")
                            });
                        limit_reached |= metadata.finish_reason.as_deref() == Some("length")
                            || metadata.stop_reason.as_deref() == Some("max_tokens");
                        emit_server_metadata_update(Some(metadata.as_ref()), stream_delta_tx);
                        self.publish(signal, stream_delta_tx);
                    }
                    RuntimeSignal::UsageUpdated { usage } => {
                        stream_usage = Some(usage);
                    }
                    RuntimeSignal::PulseEnd { usage, .. } => {
                        stream_usage = usage.or(stream_usage);
                    }
                    RuntimeSignal::Error {
                        code,
                        message,
                        recoverable,
                    } => {
                        // A closed call with broken arguments is refused below, like wrong ones.
                        incomplete_response |= !recoverable
                            || code != "incomplete_tool_arguments"
                            || broken_calls.is_empty();
                        let message = format!("stream error ({code}): {message}");
                        stream_error.get_or_insert(PulseError::new(&code, message));
                    }
                }
            }

            accumulate_usage_envelope(&mut turn_tokens, stream_usage.as_ref());
            if let Some(usage) = stream_usage.as_ref().filter(|usage| !usage.estimated) {
                let read = usage.input + usage.cache_read_input + usage.cache_creation_input;
                self.token_ratio.observe(read, counted_prompt);
            }
            tool_use_blocks.retain(|block| {
                if let ContentBlock::ToolUse { id, .. } = block {
                    !completed_tool_call_ids.contains(id)
                } else {
                    true
                }
            });

            if limit_reached && !tool_use_blocks.is_empty() && completed_tool_call_ids.is_empty() {
                let cut =
                    self.record_cut_calls(&tool_use_blocks, rounds, reply_limit, stream_delta_tx);
                if let Some(first) = &cut_call {
                    let message = cut.cut_again(first);
                    let error = PulseError::new("incomplete_tool_call", message);
                    return Err(self.fail(error, turn_tokens));
                }
                // The call never started, so asking for it once more repeats nothing.
                self.retry_cut_call(&cut, &assistant_text);
                cut_call = Some(cut);
                continue;
            }
            let lost = stream_error.filter(|_| incomplete_response);
            if incomplete_response && !tool_use_blocks.is_empty() {
                let refused = "Incomplete provider response cannot authorize a tool call";
                let error = lost.unwrap_or_else(|| refused.to_string().into());
                return Err(self.fail(error, turn_tokens));
            }
            let assistant_text_for_history = assistant_text.clone();
            let use_structured_round = use_structured_tool_protocol
                && (!self.client.is_local_endpoint() || saw_native_tool_call_block);

            saw_any_tool_round |= !tool_use_blocks.is_empty();

            // Once per call, before the user is asked and before the history is written.
            let mut refused_arguments = HashMap::new();
            for block in &mut tool_use_blocks {
                if let ContentBlock::ToolUse {
                    id, name, input, ..
                } = block
                {
                    let sent = input.clone();
                    let refusal = if broken_calls.contains(id) {
                        // Only the call without its text goes back to the provider.
                        *input = serde_json::json!({});
                        Some(broken_arguments(name))
                    } else {
                        let checked = check_arguments(
                            name,
                            input,
                            untyped_calls.contains(id),
                            self.client.extra_tool_definitions(),
                        );
                        with_missing_path(name, input, checked.err())
                    };
                    if let Some(reason) = refusal {
                        refused_arguments.insert(id.clone(), reason);
                    }
                    // Every document keeps what the tool receives, however it was written.
                    emit_stream_update(
                        stream_delta_tx,
                        ConversationStreamUpdate::ToolCallArgumentsUpdated {
                            tool_call_id: id.clone(),
                            tool_name: None,
                            arguments: input.clone(),
                        },
                    );
                    if *input != sent {
                        let corrected = RuntimeSignal::ToolCallArgumentsDelta {
                            tool_call_id: id.clone(),
                            tool_name: Some(name.clone()),
                            delta: String::new(),
                            status: ToolStatus::Pending,
                            arguments: Some(input.clone()),
                            invalid_json: false,
                        };
                        self.publish(corrected, stream_delta_tx);
                    }
                }
            }

            if let Some(message) =
                wrong_again(&tool_use_blocks, &refused_arguments, &refused_before)
            {
                self.refuse_again(&tool_use_blocks, &refused_arguments, stream_delta_tx);
                return Err(self.fail(PulseError::from(message), turn_tokens));
            }

            // Only a round in which every call passed the check gives the chance again.
            if !tool_use_blocks.is_empty() && refused_arguments.is_empty() {
                refused_before.clear();
            }
            let refused_now = refused_tools(&tool_use_blocks, &refused_arguments);
            refused_before.extend(refused_now.map(|(tool, _)| tool.to_string()));

            let assistant_history_source = if !tool_use_blocks.is_empty() && !use_structured_round {
                let rendered_tool_calls = render_tool_calls_for_history(&tool_use_blocks);
                if assistant_text_for_history.is_empty() {
                    rendered_tool_calls
                } else {
                    format!("{assistant_text_for_history}\n{rendered_tool_calls}")
                }
            } else if assistant_text_for_history.is_empty() && !tool_use_blocks.is_empty() {
                render_tool_calls_for_text_protocol(&tool_use_blocks)
            } else {
                assistant_text_for_history.clone()
            };
            let assistant_history_text = truncate_for_history(
                &assistant_history_source,
                limits.max_assistant_history_chars,
            );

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

                self.api_messages.push(ApiMessage {
                    role: "assistant".to_string(),
                    content: Content::Blocks(assistant_content_blocks),
                    cache_hint: None,
                });
            } else {
                self.api_messages.push(ApiMessage {
                    role: "assistant".to_string(),
                    content: Content::Text(assistant_history_text),
                    cache_hint: None,
                });
            }
            last_assistant_text_for_history = assistant_text_for_history.clone();

            if tool_use_blocks.is_empty() {
                let needs_evidence = lost.is_none()
                    && self.client.is_local_endpoint()
                    && requires_tool_evidence
                    && !saw_any_tool_round;
                if needs_evidence && forced_tool_retry_count < 2 && rounds < max_tool_rounds {
                    forced_tool_retry_count += 1;
                    self.api_messages.push(ApiMessage {
                        role: "user".to_string(),
                        content: Content::Text(core_policy.tool_retry_instruction().to_string()),
                        cache_hint: None,
                    });
                    continue;
                }
                if needs_evidence {
                    let msg =
                        render_missing_tool_evidence_guard_message(&assistant_text_for_history);
                    if let Some(guard_line) = msg.lines().find(|l| l.starts_with("[loop guard]")) {
                        let line = guard_line.to_string();
                        self.publish(RuntimeSignal::TranscriptLine { line }, stream_delta_tx);
                        emit_stream_update(
                            stream_delta_tx,
                            ConversationStreamUpdate::TranscriptLine(guard_line.to_string()),
                        );
                    }
                    self.finish_turn_doc(PulseOutcome::Completed, self.last_turn_tokens);
                    return Ok(msg);
                }
                self.promote_thinking_blocks_to_final_text(stream_delta_tx);
                self.last_turn_tokens = turn_tokens;
                if incomplete_response {
                    let unnamed = || "The answer is incomplete".to_string().into();
                    return Err(self.fail(lost.unwrap_or_else(unnamed), turn_tokens));
                }
                self.finish_turn_doc(PulseOutcome::Completed, turn_tokens);
                return Ok(assistant_text_for_history);
            }

            let mut tool_result_blocks = Vec::new();
            let mut text_protocol_tool_results = Vec::new();
            if refused_arguments.is_empty()
                && should_parallelize_tool_round(&tool_use_blocks, require_tool_approval)
            {
                let completed_calls = self
                    .execute_parallel_tool_round(
                        &tool_use_blocks,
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

                    let final_status = if result.is_err() {
                        ToolStatus::Error
                    } else {
                        ToolStatus::Complete
                    };
                    self.set_tool_call_status(&id, final_status, stream_delta_tx);

                    if name == "read_file"
                        && result.is_ok()
                        && let Some(path) = input.get("path").and_then(|v| v.as_str())
                    {
                        let offset = input.get("offset").and_then(serde_json::Value::as_u64);
                        last_read_file_anchor = Some((path.to_string(), offset));
                    }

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
                        &self.format_tool_result_for_history(
                            &name,
                            &input,
                            &result,
                            use_structured_round,
                        ),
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
                        let refusal = refused_arguments
                            .remove(&id)
                            .map(|mut reason| {
                                if missing_read_only_location_prompt(&name, &input).is_some()
                                    && !broken_calls.contains(&id)
                                    && let Some((last_path, last_offset)) = &last_read_file_anchor
                                {
                                    let offset = last_offset
                                        .map_or_else(String::new, |at| format!(" at offset {at}"));
                                    reason.push_str(&format!(
                                        " You were most recently reading '{last_path}'{offset} — specify that path to continue."
                                    ));
                                }
                                reason
                            })
                            .or_else(|| {
                                mutating_tool_read_only_conflict_prompt(&original_user_input, &name)
                            })
                            .or_else(|| {
                                tests_only_mutation_conflict_prompt(turn_tool_policy, &name, &input)
                            });
                        if let Some(refusal) = refusal {
                            self.set_tool_call_status(&id, ToolStatus::Cancelled, stream_delta_tx);
                            self.push_tool_result_block(
                                StreamBlock::ToolResult {
                                    evidence: None,
                                    tool_call_id: id.clone(),
                                    output: refusal.clone(),
                                    is_error: true,
                                },
                                stream_delta_tx,
                            );
                            self.say(&refusal, stream_delta_tx);
                            emit_tool_error(
                                &name,
                                &refusal,
                                id,
                                use_structured_round,
                                limits.max_tool_result_history_chars,
                                &mut tool_result_blocks,
                                &mut text_protocol_tool_results,
                            );
                            continue;
                        }

                        let tool_requires_approval =
                            require_tool_approval || tool_requires_confirmation(&name);

                        if tool_requires_approval {
                            self.set_tool_call_status(
                                &id,
                                ToolStatus::WaitingApproval,
                                stream_delta_tx,
                            );
                        }
                        let approved = if tool_requires_approval {
                            self.request_tool_approval(&name, &input, stream_delta_tx)
                                .await
                        } else {
                            true
                        };

                        if approved {
                            self.set_tool_call_status(&id, ToolStatus::Executing, stream_delta_tx);
                        } else {
                            self.set_tool_call_status(&id, ToolStatus::Cancelled, stream_delta_tx);
                        }

                        if !approved {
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
                            self.say(&denial, stream_delta_tx);
                            emit_tool_error(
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

                        let undo_snapshot = self.capture_undo_snapshot(&name, &input);

                        let mut evidence = None;
                        let result = self
                            .execute_with_evidence(
                                &mut evidence,
                                &name,
                                &input,
                                tool_timeout,
                                stream_delta_tx,
                            )
                            .await;

                        if result.is_ok()
                            && let Some(cp) = undo_snapshot
                        {
                            self.push_undo_checkpoint(cp);
                        }

                        if result.is_ok()
                            && name == "read_file"
                            && let Some(path) = input.get("path").and_then(|v| v.as_str())
                        {
                            let offset = input.get("offset").and_then(serde_json::Value::as_u64);
                            last_read_file_anchor = Some((path.to_string(), offset));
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
                                evidence,
                                tool_call_id: id.clone(),
                                output: output_for_stream,
                                is_error: result.is_err(),
                            },
                            stream_delta_tx,
                        );

                        let history_content = truncate_for_history(
                            &self.format_tool_result_for_history(
                                &name,
                                &input,
                                &result,
                                use_structured_round,
                            ),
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

            if self.round_made_progress() {
                rounds_without_progress = 0;
                continue;
            }
            rounds_without_progress += 1;
            if rounds_without_progress == 2 {
                self.api_messages.push(ApiMessage {
                    role: "user".to_string(),
                    content: Content::Text(
                        core_policy.repeated_tool_round_instruction().to_string(),
                    ),
                    cache_hint: None,
                });
            } else if rounds_without_progress > 2 {
                let message = render_repeated_tool_guard_message(&last_assistant_text_for_history);
                return Err(self.fail(PulseError::from(message), self.last_turn_tokens));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_tool_error(
    tool_name: &str,
    clarification: &str,
    tool_use_id: String,
    use_structured_round: bool,
    max_tool_result_history_chars: usize,
    tool_result_blocks: &mut Vec<ContentBlock>,
    text_protocol_tool_results: &mut Vec<String>,
) {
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
