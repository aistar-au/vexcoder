use super::*;
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::{NoticeSeverity, PulseEntry, PulseError};
use crate::state::{OWN_TEXT_INDEX, StreamBlock};

fn compact_preview_text(text: &str) -> String {
    const MAX_SUMMARY_WIDTH: usize = 60;

    let compact = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if compact.is_empty() || compact.len() <= MAX_SUMMARY_WIDTH {
        return compact;
    }

    let mut end = compact.floor_char_boundary(MAX_SUMMARY_WIDTH);
    if let Some(space_pos) = compact[..end].rfind(' ')
        && space_pos > MAX_SUMMARY_WIDTH / 2
    {
        end = space_pos;
    }
    format!("{}\u{2026}", &compact[..end])
}

fn clip_transcript_line(line: &mut String) {
    const MAX_TRANSCRIPT_LINE_CHARS: usize = 512;
    if line.len() > MAX_TRANSCRIPT_LINE_CHARS {
        let end = line.floor_char_boundary(MAX_TRANSCRIPT_LINE_CHARS);
        let omitted = line.len() - end;
        line.truncate(end);
        line.push_str(&format!("... (+{omitted} more chars omitted)"));
    }
}

impl TuiMode {
    fn alloc_step_id(&mut self) -> u64 {
        let id = self.task_doc.info.next_step_id;
        self.task_doc.info.next_step_id = self.task_doc.info.next_step_id.saturating_add(1);
        id
    }

    fn append_turn_entry(&mut self, entry: PulseEntry) {
        if let Some(active) = self.task_doc.active_pulse.as_mut() {
            active.entries.push(entry);
        }
    }

    pub(super) fn push_document_notice(&mut self, message: String, severity: NoticeSeverity) {
        if self.task_doc.active_pulse.is_some() {
            let step_id = self.alloc_step_id();
            self.append_turn_entry(PulseEntry::SystemNotice {
                step_id,
                message,
                severity,
            });
        } else {
            self.pre_session_notices.push(message);
        }
    }

    /// Applies what the conversation applied to its own document. What is done here besides that
    /// is about the screen only.
    fn on_runtime_signal(&mut self, mut signal: RuntimeSignal) {
        if let RuntimeSignal::TranscriptLine { line } = &mut signal {
            clip_transcript_line(line);
        }
        // These come often and add no row by themselves.
        let adds_rows = !matches!(
            signal,
            RuntimeSignal::TranscriptBlockDelta { .. } | RuntimeSignal::ServerMetadata { .. }
        );
        let previous_output_len = adds_rows.then(|| self.expanded_output_row_count());
        if let Some(active) = self.task_doc.active_pulse.as_mut() {
            match &signal {
                RuntimeSignal::ServerMetadata { .. } if active.cancel_pending => return,
                RuntimeSignal::TranscriptBlockStart {
                    index,
                    block: StreamBlock::FinalText { .. },
                } => {
                    let answered = active.entries.iter().any(|entry| match entry {
                        PulseEntry::AssistantBlock { block, .. } => {
                            block.block_index < OWN_TEXT_INDEX && !block.content.is_empty()
                        }
                        _ => false,
                    });
                    if *index >= OWN_TEXT_INDEX && answered {
                        // The result of the call says the same.
                        return;
                    }
                }
                _ => {}
            }
            let says_answer = matches!(
                signal,
                RuntimeSignal::TranscriptBlockStart {
                    block: StreamBlock::FinalText { .. },
                    ..
                } | RuntimeSignal::TranscriptBlockPhaseUpdated {
                    phase: crate::runtime::AssistantPhase::Final,
                    ..
                }
            );
            if says_answer && self.ttft.is_none() {
                self.ttft = self.turn_started_at.map(|started| started.elapsed());
                let millis = self.ttft.map(|ttft| ttft.as_millis());
                active.ttft_ms = millis.and_then(|millis| millis.try_into().ok());
            }
            if adds_rows {
                self.task_doc.info.status = TaskStatus::Running;
            }
            let follows_call = self.timeline_follow_mode
                && matches!(signal, RuntimeSignal::ToolCallStarted { .. });
            if matches!(signal, RuntimeSignal::ToolCallCompleted { .. }) {
                self.invalidate_file_prompt_entries();
            }
            self.task_doc_condenser
                .apply_runtime_signal(&mut self.task_doc, signal);
            if follows_call {
                self.selected_timeline_index = self.timeline_entry_count().saturating_sub(1);
                self.inspector_scroll_offset = 0;
            }
        } else if let RuntimeSignal::TranscriptLine { line } = signal {
            self.pre_session_notices.push(line);
        }
        self.clamp_transcript_after_mutation();
        if let Some(previous) = previous_output_len {
            self.preserve_transcript_scroll_on_growth(previous);
        }
    }

    pub(super) fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        match update {
            UiUpdate::Signal(signal) => self.on_runtime_signal(*signal),
            // Each of these says again what a signal says.
            UiUpdate::TranscriptLine(_)
            | UiUpdate::StreamDelta(_)
            | UiUpdate::ServerMetadata(_)
            | UiUpdate::StreamBlockStart { .. }
            | UiUpdate::StreamBlockDelta { .. }
            | UiUpdate::StreamBlockComplete { .. }
            | UiUpdate::ToolCallArgumentsUpdated { .. } => {}
            UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                tool_name,
                input_preview,
                response_tx,
            }) => {
                if self
                    .task_doc
                    .active_pulse
                    .as_ref()
                    .is_some_and(|t| t.cancel_pending)
                {
                    let _ = response_tx.send(false);
                    return;
                }
                self.resolve_pending_approval(false, ctx);
                self.resolve_pending_patch_approval(false);
                if self.read_only_turn_active {
                    let _ = response_tx.send(false);
                    return;
                }
                if self.overlay_state.auto_approve_session {
                    let step_id = self.pending_tool_step_id(&tool_name, &input_preview);
                    self.mark_tool_step_approved(step_id);
                    let _ = response_tx.send(true);
                    self.push_document_notice(
                        format!("[approval] {tool_name} auto-approved for session"),
                        NoticeSeverity::Info,
                    );
                    return;
                }
                if let Some((capability, scope)) = tool_capability(&tool_name).and_then(|cap| {
                    self.task_doc
                        .info
                        .active_grants
                        .get(&cap)
                        .copied()
                        .map(|scope| (cap, scope))
                }) {
                    if matches!(scope, ApprovalScope::Once) {
                        self.task_doc.info.active_grants.remove(&capability);
                    }
                    let step_id = self.pending_tool_step_id(&tool_name, &input_preview);
                    self.mark_tool_step_approved(step_id);
                    let _ = response_tx.send(true);
                    self.push_document_notice(
                        format!(
                            "[approval] {tool_name} auto-approved via {} grant",
                            scope_to_label(scope)
                        ),
                        NoticeSeverity::Info,
                    );
                    return;
                }
                let summary = summarize_tool_approval_context(&tool_name, &input_preview);
                let step_id = self.pending_tool_step_id(&tool_name, &input_preview);
                let previous_output_len = self.expanded_output_row_count();
                self.push_document_notice(
                    format!("[approval] {summary} · awaiting approval"),
                    NoticeSeverity::Info,
                );
                {
                    let compact = compact_preview_text(&input_preview);
                    if !compact.is_empty() {
                        self.push_document_notice(
                            format!("[approval_detail] Input: {compact}"),
                            NoticeSeverity::Info,
                        );
                    }
                }
                self.preserve_transcript_scroll_on_growth(previous_output_len);
                self.overlay_state.pending_approval = Some(PendingApproval {
                    step_id,
                    tool_name,
                    input_preview,
                    action: PendingApprovalAction::Tool(response_tx),
                });
                self.set_task_status(TaskStatus::AwaitingApproval);
            }

            UiUpdate::EditLoopComplete {
                outcome,
                last_validation_result,
            } => {
                if let Some(t) = self.task_doc.active_pulse.as_mut() {
                    t.command_sessions.clear();
                }
                self.last_error_message = None;
                if let Some(result) = last_validation_result
                    && let Some(edit_loop) = self.active_edit_loop.as_mut()
                {
                    edit_loop.set_last_validation_result(result);
                }
                self.resolve_pending_approval(false, ctx);
                self.resolve_pending_patch_approval(false);
                if let Some(active) = self.task_doc.active_pulse.as_mut() {
                    active.cancel_pending = false;
                }
                match &outcome {
                    EditLoopOutcome::Success {
                        patch_applied,
                        validate_passed,
                    } => {
                        self.push_document_notice(
                            format!("[edit loop complete: patch_applied={patch_applied} validate_passed={validate_passed}]"),
                            NoticeSeverity::Info,
                        );
                    }
                    EditLoopOutcome::MaxTurnsReached { last_error } => {
                        let msg = last_error
                            .as_ref()
                            .map(|e| format!("[edit loop reached max pulses — last error: {e}]"))
                            .unwrap_or_else(|| "[edit loop reached max pulses]".to_string());
                        self.push_document_notice(msg, NoticeSeverity::Warning);
                    }
                    EditLoopOutcome::ApprovalDenied => {
                        self.push_document_notice(
                            "[edit loop aborted: approval denied]".to_string(),
                            NoticeSeverity::Warning,
                        );
                    }
                    EditLoopOutcome::Cancelled => {
                        self.push_document_notice(
                            "[edit loop cancelled]".to_string(),
                            NoticeSeverity::Info,
                        );
                    }
                }
                self.last_turn_duration = self.turn_started_at.map(|s| s.elapsed());
                self.last_turn_ttft = self.ttft;
                self.append_turn_timing_line();

                if self.task_doc.active_pulse.is_some() {
                    let turn_outcome = match &outcome {
                        EditLoopOutcome::Success { .. } => PulseOutcome::Completed,
                        EditLoopOutcome::MaxTurnsReached { .. } => PulseOutcome::MaxTurnsReached,
                        EditLoopOutcome::ApprovalDenied => PulseOutcome::Cancelled,
                        EditLoopOutcome::Cancelled => PulseOutcome::Cancelled,
                    };
                    let turn_tokens = ctx.session_tokens_rollup().last_pulse();
                    self.task_doc_condenser.finish_turn(
                        &mut self.task_doc,
                        turn_outcome,
                        turn_tokens,
                        crate::runtime::session_task::now_millis(),
                    );
                    if matches!(outcome, EditLoopOutcome::Success { .. }) {
                        self.task_doc.info.status = TaskStatus::Completed;
                    }
                    self.persist_task_document();
                    self.reset_turn_capture();
                }
                self.clamp_transcript_after_mutation();
                self.transcript_scroll_offset = 0;
                self.inspector_scroll_offset = 0;
                self.read_only_turn_active = false;
                self.turn_completion_pending = None;
            }

            UiUpdate::CommandSessionStarted {
                session_id,
                command,
            } => {
                self.begin_command_session_with_id(session_id, command);
            }

            UiUpdate::CommandSessionAttached { session_id, pid } => {
                if let Some(session) = self
                    .task_doc
                    .active_pulse
                    .as_mut()
                    .and_then(|t| t.command_sessions.get_mut(&session_id))
                {
                    session.pid = pid;
                }
            }

            UiUpdate::CommandSessionFinished { session_id } => {
                if let Some(active) = self.task_doc.active_pulse.as_mut() {
                    active.command_sessions.remove(&session_id);
                }
                self.complete_turn_if_idle(ctx);
            }

            UiUpdate::PulseComplete {
                outcome, tokens, ..
            } => {
                self.turn_completion_pending = Some((outcome, tokens));
                self.complete_turn_if_idle(ctx);
            }

            UiUpdate::ContextCompacted {
                messages_before,
                messages_after,
                summary,
            } => {
                use crate::runtime::ContextCompactionRecord;
                let turn_index = self.task_doc.completed_turns.len();
                self.task_doc
                    .context_compaction
                    .push(ContextCompactionRecord {
                        turn_index,
                        messages_before,
                        messages_after,
                        summary,
                    });
            }

            UiUpdate::Error(PulseError { message: msg, .. }) => {
                if let Some(t) = self.task_doc.active_pulse.as_mut() {
                    t.command_sessions.clear();
                }
                self.resolve_pending_approval(false, ctx);
                self.resolve_pending_patch_approval(false);
                self.last_turn_duration = self.turn_started_at.map(|s| s.elapsed());
                self.last_error_message = Some(msg.clone());
                self.push_document_notice(msg.clone(), NoticeSeverity::Error);
                if let Some(active) = self.task_doc.active_pulse.as_mut() {
                    active.cancel_pending = false;
                }
                self.read_only_turn_active = false;
                self.transcript_scroll_offset = 0;
                self.inspector_scroll_offset = 0;
                let tokens = ctx.session_tokens_rollup().last_pulse();
                self.task_doc_condenser.finish_turn(
                    &mut self.task_doc,
                    PulseOutcome::Failed { message: msg },
                    tokens,
                    crate::runtime::session_task::now_millis(),
                );
                self.set_task_status(TaskStatus::Failed);
                self.turn_completion_pending = None;
                self.reset_turn_capture();
            }
        }
    }
}
