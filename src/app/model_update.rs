use super::*;
use crate::runtime::{AcceptedFrame, NoticeSeverity, PulseEntry, RuntimeSignal, task_run::TaskRun};
use crate::state::StreamBlock;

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

    fn finish_model_error(&mut self, msg: String, ctx: &mut RuntimeContext) {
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
        self.turn_completion_pending = false;
        self.reset_turn_capture();
    }

    pub(super) fn start_projection(&mut self, ctx: &mut RuntimeContext) {
        if ctx.project_results
            && let Some(active) = &self.task_doc.active_pulse
        {
            let mut writer = TaskRun::local(self.current_task_id());
            if let Err(error) = writer.begin(
                u32::try_from(active.turn_index + 1).unwrap_or(u32::MAX),
                active.input.clone(),
            ) {
                self.finish_model_error(error.to_string(), ctx);
                return;
            }
            ctx.project_local(writer);
        }
    }

    pub(super) fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        match update {
            UiUpdate::Accepted(frame) => self.on_accepted(&frame, ctx),
            UiUpdate::ValidationReady(result) => {
                if let Some(driver) = &mut self.active_edit_loop {
                    driver.set_last_validation_result(result);
                }
            }
            UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                request_id: _,
                call_id: _,
                tool_name,
                input_preview,
                response_tx,
                ..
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
                if self.overlay_state.auto_approve_session
                    && !ToolApprovalRequest::one_use(&tool_name)
                {
                    let step_id = self.pending_tool_step_id(&tool_name, &input_preview);
                    self.mark_tool_step_approved(step_id);
                    let _ = response_tx.send(true);
                    self.push_document_notice(
                        format!("[approval] {tool_name} auto-approved for session"),
                        NoticeSeverity::Info,
                    );
                    return;
                }
                if let Some((capability, scope)) = capability_for_tool_name(&tool_name)
                    .filter(|_| !ToolApprovalRequest::one_use(&tool_name))
                    .and_then(|cap| {
                        self.task_doc
                            .info
                            .active_grants
                            .get(&cap)
                            .copied()
                            .map(|scope| (cap, scope))
                    })
                {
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

            other => {
                if self.task_doc.active_pulse.is_none() {
                    if let UiUpdate::Error(message) = other {
                        self.finish_model_error(message, ctx);
                    }
                    return;
                }
                if let UiUpdate::EditLoopComplete {
                    last_validation_result: Some(result),
                    ..
                } = &other
                    && let Some(driver) = &mut self.active_edit_loop
                {
                    driver.set_last_validation_result(result.clone());
                }
                if let Err(error) = self.publish(other, ctx) {
                    self.finish_model_error(error.to_string(), ctx);
                }
            }
        }
    }

    fn publish(&mut self, update: UiUpdate, ctx: &RuntimeContext) -> anyhow::Result<()> {
        if self.writer.is_none() {
            let mut writer = TaskRun::local(self.current_task_id());
            let active = self.task_doc.active_pulse.as_ref().expect("open pulse");
            writer.begin(u32::try_from(active.turn_index + 1)?, active.input.clone())?;
            self.writer = Some(writer);
        }
        let writer = self.writer.as_mut().unwrap();
        let tokens = ctx.session_tokens_rollup().last_pulse();
        match &update {
            UiUpdate::StreamDelta(_) if self.stream_uses_structured_final_output => return Ok(()),
            UiUpdate::StreamBlockStart {
                index,
                block: StreamBlock::FinalText { content },
            } => {
                if !self.stream_uses_structured_final_output
                    && let Some(active) = self.task_doc.active_pulse.as_mut()
                    && matches!(active.entries.last(),Some(PulseEntry::AssistantBlock{block,..}) if block.content==*content && !content.is_empty())
                {
                    active.entries.pop();
                }
                self.stream_uses_structured_final_output = true;
                writer.ingest(
                    UiUpdate::StreamBlockStart {
                        index: *index,
                        block: StreamBlock::FinalText {
                            content: content.clone(),
                        },
                    },
                    tokens,
                )?;
            }
            // A materialized call can arrive with its initial status already set.
            UiUpdate::StreamBlockStart {
                index,
                block:
                    StreamBlock::ToolCall {
                        id,
                        name,
                        input,
                        status,
                    },
            } if *status != crate::state::ToolStatus::Pending
                && !writer.normalizer.has_call(id) =>
            {
                writer.ingest(
                    UiUpdate::StreamBlockStart {
                        index: *index,
                        block: StreamBlock::ToolCall {
                            id: id.clone(),
                            name: name.clone(),
                            input: input.clone(),
                            status: crate::state::ToolStatus::Pending,
                        },
                    },
                    tokens,
                )?;
                let completed = *index;
                writer.ingest(update, tokens)?;
                writer.ingest(UiUpdate::StreamBlockComplete { index: completed }, tokens)?;
            }
            _ => {
                writer.ingest(update, tokens)?;
            }
        }
        for frame in writer.drain() {
            self.on_accepted(&frame, ctx);
        }
        Ok(())
    }

    pub(super) fn display_frame(&mut self, frame: &AcceptedFrame, ctx: &RuntimeContext) {
        let envelope = frame.envelope();
        let signal = &envelope.signal;
        let at = envelope
            .emitted_at
            .parse::<jiff::Timestamp>()
            .expect("accepted timestamp")
            .as_millisecond()
            .max(0) as u64;
        if let RuntimeSignal::PulseStart { input } = signal {
            if self.task_doc.active_pulse.is_none() {
                self.task_doc.info.id = envelope.task_id.clone();
                self.task_doc_condenser.begin_turn(
                    &mut self.task_doc,
                    input.clone().unwrap_or_default(),
                    at,
                    crate::state::PulseToolPolicy::Default,
                );
            }
            return;
        }
        let before = self.expanded_output_row_count();
        if self.ttft.is_none() && matches!(signal, RuntimeSignal::TranscriptBlockDelta { .. }) {
            self.ttft = self.turn_started_at.map(|t| t.elapsed());
        }
        if let RuntimeSignal::ToolCallCompleted { tool_call_id, .. } = signal
            && let Some(active) = self.task_doc.active_pulse.as_mut()
            && let Some((name, input)) = active.entries.iter().find_map(|e| match e {
                PulseEntry::ToolCall {
                    id, name, input, ..
                } if id == tool_call_id => Some((name, input)),
                _ => None,
            })
        {
            note_changed_files_from_tool_call(&mut active.changed_files, name, input);
            if !active.changed_files.is_empty() {
                self.invalidate_file_prompt_entries();
            }
        }
        self.task_doc_condenser
            .apply_at(&mut self.task_doc, signal.clone(), at);
        if matches!(signal, RuntimeSignal::ToolCallStarted { .. }) && self.timeline_follow_mode {
            self.selected_timeline_index = self.timeline_entry_count().saturating_sub(1);
            self.inspector_scroll_offset = 0;
        }
        if let Some(verdict) = &frame.verdict {
            if verdict.status == TaskStatus::Completed
                && self.active_edit_loop.is_none()
                && verdict.notice.is_none()
            {
                self.turn_completion_pending = true;
                self.complete_turn_if_idle(ctx);
                return;
            }
            self.last_error_message = None;
            self.last_turn_duration = self.turn_started_at.map(|s| s.elapsed());
            self.last_turn_ttft = self.ttft;
            if let Some(active) = self.task_doc.active_pulse.as_mut() {
                active.command_sessions.clear();
            }
            match verdict.status {
                TaskStatus::Completed => {
                    self.push_document_notice("State synchronized.".into(), NoticeSeverity::Info)
                }
                TaskStatus::Cancelled => {
                    self.push_document_notice("Edit cancelled.".into(), NoticeSeverity::Info)
                }
                TaskStatus::MaxTurnsReached => {}
                _ => {
                    if let Some(message) = &verdict.notice {
                        let severity = if self.active_edit_loop.is_none()
                            && verdict.status == TaskStatus::Failed
                        {
                            self.last_error_message = Some(message.clone());
                            NoticeSeverity::Error
                        } else {
                            NoticeSeverity::Warning
                        };
                        self.push_document_notice(message.clone(), severity);
                    }
                }
            }
            self.append_turn_timing_line();
            verdict.finish(&mut self.task_doc, at);
            self.persist_task_document();
            self.reset_turn_capture();
            self.transcript_scroll_offset = 0;
            self.inspector_scroll_offset = 0;
            self.read_only_turn_active = false;
        }
        self.clamp_transcript_after_mutation();
        self.preserve_transcript_scroll_on_growth(before);
    }
}
