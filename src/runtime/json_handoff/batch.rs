use super::derived::{DerivedTurnState, turn_tokens_from_usage};
use super::{DerivedBatchRecords, RuntimeEnvelope, RuntimeSignal};
use crate::pulse_evidence::{SummaryRecord, TurnEvidenceRecord, command_evidence_from_tool_result};
use crate::runtime::TaskStatus;
use crate::state::{StreamBlock, ToolStatus};
use crate::usage::PulseTokens;
use std::collections::{BTreeSet, HashMap};

/// Live and replay consumers retain only the fields needed for headless output.
#[derive(Default)]
pub(crate) struct BatchProjection {
    task_id: Option<String>,
    instructions_path: Option<String>,
    active: Option<DerivedTurnState>,
    provisional: HashMap<usize, String>,
    changed: BTreeSet<String>,
    recorded_calls: BTreeSet<String>,
    pulses: Vec<TurnEvidenceRecord>,
    status: Option<TaskStatus>,
    limit: bool,
}

impl BatchProjection {
    pub(crate) fn new(instructions_path: Option<String>) -> Self {
        Self {
            instructions_path,
            ..Self::default()
        }
    }

    pub(crate) fn apply(&mut self, envelope: &RuntimeEnvelope) {
        self.task_id.get_or_insert_with(|| envelope.task_id.clone());
        match &envelope.signal {
            RuntimeSignal::PulseStart { input } => {
                if let Some(state) = self.active.take() {
                    self.pulses
                        .push(state.into_record(self.instructions_path.clone()));
                }
                self.recorded_calls.clear();
                self.provisional.clear();
                self.active = Some(DerivedTurnState {
                    pulse: envelope.pulse as usize,
                    input: input.clone().unwrap_or_default(),
                    ..DerivedTurnState::default()
                });
            }
            RuntimeSignal::TranscriptBlockStart { index, block } => {
                // A completed provisional block can be promoted without replaying its deltas.
                let previous = self.provisional.remove(index);
                match block {
                    StreamBlock::Thinking {
                        content,
                        collapsed: false,
                    } => {
                        self.provisional.insert(*index, content.clone());
                    }
                    StreamBlock::FinalText { content } => {
                        if let Some(state) = self.active.as_mut() {
                            let text = if content.is_empty() {
                                previous.unwrap_or_default()
                            } else {
                                content.clone()
                            };
                            state.start_final_text_block(*index, text);
                        }
                    }
                    StreamBlock::ToolCall { .. } => self.provisional.clear(),
                    _ => {}
                }
            }
            RuntimeSignal::TranscriptBlockPhaseUpdated {
                index,
                phase: super::AssistantPhase::Final,
                ..
            } => {
                if let Some(state) = self.active.as_mut()
                    && let Some(text) = self.provisional.remove(index)
                {
                    state.start_final_text_block(*index, text);
                }
            }
            RuntimeSignal::TranscriptBlockDelta { index, delta } => {
                if let Some(text) = self.provisional.get_mut(index) {
                    text.push_str(delta);
                }
                if let Some(state) = self.active.as_mut() {
                    state.append_final_text_delta(*index, delta);
                }
            }
            RuntimeSignal::TranscriptBlockComplete { index } => {
                if let Some(state) = self.active.as_mut() {
                    state.complete_final_text_block(*index);
                }
            }
            RuntimeSignal::ToolCallCompleted {
                tool_call_id,
                tool_name,
                status,
                ..
            }
            | RuntimeSignal::ToolCallFailed {
                tool_call_id,
                tool_name,
                status,
                ..
            } => {
                if let Some(state) = self.active.as_mut()
                    && let Some(name) = tool_name
                    && let Some(evidence) =
                        command_evidence_from_tool_result(name, *status == ToolStatus::Error)
                    && self.recorded_calls.insert(tool_call_id.clone())
                {
                    state.command_history.push(evidence);
                }
            }
            RuntimeSignal::PulseEnd {
                status,
                usage,
                changed_files,
            } => {
                self.provisional.clear();
                self.status = Some(if self.limit {
                    TaskStatus::MaxTurnsReached
                } else {
                    match status.as_str() {
                        "completed" => TaskStatus::Completed,
                        "cancelled" => TaskStatus::Cancelled,
                        _ => TaskStatus::Failed,
                    }
                });
                if let Some(mut state) = self.active.take() {
                    state.changed_files = changed_files.clone();
                    state.tokens = usage
                        .as_ref()
                        .map_or_else(PulseTokens::default, turn_tokens_from_usage);
                    for path in &state.changed_files {
                        self.changed.insert(path.clone());
                    }

                    self.pulses
                        .push(state.into_record(self.instructions_path.clone()));
                }
            }
            RuntimeSignal::MaxTurnsReached { .. } => {
                self.limit = true;
            }
            RuntimeSignal::Error {
                message,
                recoverable: false,
                ..
            } => {
                if let Some(state) = self.active.as_mut() {
                    state.flush_open_final_text_blocks();
                    state.transcript_response.push_str(message);
                }
            }
            RuntimeSignal::TranscriptLine { .. }
            | RuntimeSignal::ToolCallStarted { .. }
            | RuntimeSignal::ToolCallArgumentsDelta { .. }
            | RuntimeSignal::ToolCallStatusUpdated { .. }
            | RuntimeSignal::TranscriptBlockPhaseUpdated { .. }
            | RuntimeSignal::ServerMetadata { .. }
            | RuntimeSignal::UsageUpdated { .. }
            | RuntimeSignal::ApprovalRequest { .. }
            | RuntimeSignal::ApprovalResolved { .. }
            | RuntimeSignal::ValidationResult { .. }
            | RuntimeSignal::Error { .. } => {}
        }
    }

    pub(crate) fn status(&self) -> Option<TaskStatus> {
        self.status.clone()
    }

    pub(crate) fn finish(mut self) -> DerivedBatchRecords {
        if let Some(state) = self.active.take() {
            self.pulses
                .push(state.into_record(self.instructions_path.clone()));
        }
        let summary = self
            .task_id
            .zip(self.status)
            .map(|(task_id, status)| SummaryRecord {
                summary: true,
                status: format!("{status:?}"),
                task_id,
                total_turns: self.pulses.len(),
                instructions_path: self.instructions_path,
                changed_files: self.changed.into_iter().collect(),
                session_tasks: Vec::new(),
            });
        DerivedBatchRecords {
            pulses: self.pulses,
            summary,
            max_turns_reached: self.limit,
        }
    }
}

pub fn derive_batch_records(
    envelopes: &[RuntimeEnvelope],
    instructions_path: Option<String>,
) -> DerivedBatchRecords {
    let mut projection = BatchProjection::new(instructions_path);
    for frame in envelopes {
        projection.apply(frame);
    }
    projection.finish()
}
