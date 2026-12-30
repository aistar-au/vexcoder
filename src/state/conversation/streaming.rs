use super::super::stream_block::{StreamBlock, ToolStatus};
use super::{ConversationManager, ConversationStreamUpdate};
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::task_document::PulseEntry;
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::tokio::sync::mpsc;

impl ConversationManager {
    pub(super) fn emit_stream_block_start_update(
        &mut self,
        index: usize,
        block: StreamBlock,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        emit_stream_update(
            stream_delta_tx,
            ConversationStreamUpdate::BlockStart { index, block },
        );
    }

    pub(super) fn record_tool_call_started_at(
        &mut self,
        tool_call_id: &str,
        started_at: UtcTimestamp,
    ) {
        self.tool_call_started_at
            .insert(tool_call_id.to_string(), started_at);
    }

    fn take_tool_call_timing(
        &mut self,
        tool_call_id: &str,
        completed_at: UtcTimestamp,
    ) -> (Option<String>, Option<u64>) {
        let Some(started_at) = self.tool_call_started_at.remove(tool_call_id) else {
            return (None, None);
        };

        let duration_ms = completed_at.elapsed_millis_since(started_at);

        (Some(started_at.wire_millis()), Some(duration_ms))
    }

    pub(super) fn tool_result_signal(
        &mut self,
        tool_call_id: &str,
        tool_name: Option<String>,
        output: String,
        is_error: bool,
        completed_at: UtcTimestamp,
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
    ) -> RuntimeSignal {
        let completed_at_value = completed_at.wire_millis();
        let (started_at, duration_ms) = self.take_tool_call_timing(tool_call_id, completed_at);

        if is_error {
            RuntimeSignal::ToolCallFailed {
                evidence,
                tool_call_id: tool_call_id.to_string(),
                tool_name,
                status: ToolStatus::Error,
                started_at,
                completed_at: completed_at_value,
                duration_ms,
                output,
            }
        } else {
            RuntimeSignal::ToolCallCompleted {
                evidence,
                tool_call_id: tool_call_id.to_string(),
                tool_name,
                status: ToolStatus::Complete,
                started_at,
                completed_at: completed_at_value,
                duration_ms,
                output,
            }
        }
    }

    pub(super) fn set_tool_call_status(
        &mut self,
        tool_call_id: &str,
        status: ToolStatus,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let emit_info: Option<(usize, StreamBlock)> = {
            self.task_doc
                .as_ref()
                .and_then(|d| d.active_pulse.as_ref())
                .and_then(|active| {
                    active
                        .entries
                        .iter()
                        .enumerate()
                        .find_map(|(entry_idx, entry)| {
                            if let PulseEntry::ToolCall {
                                id, name, input, ..
                            } = entry
                                && id == tool_call_id
                            {
                                return Some((
                                    entry_idx,
                                    StreamBlock::ToolCall {
                                        id: id.clone(),
                                        name: name.clone(),
                                        input: input.clone(),
                                        status: status.clone(),
                                    },
                                ));
                            }
                            None
                        })
                })
        };

        if let Some((index, block)) = emit_info {
            self.apply_doc_delta(RuntimeSignal::ToolCallStatusUpdated {
                tool_call_id: tool_call_id.to_string(),
                status,
            });
            emit_stream_update(
                stream_delta_tx,
                ConversationStreamUpdate::BlockStart { index, block },
            );
        }
    }

    pub(super) fn push_tool_result_block(
        &mut self,
        block: StreamBlock,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        if let StreamBlock::ToolResult {
            ref evidence,
            ref tool_call_id,
            ref output,
            is_error,
        } = block
        {
            let tool_name = self
                .task_doc
                .as_ref()
                .and_then(|d| d.active_pulse.as_ref())
                .and_then(|a| {
                    a.entries.iter().rev().find_map(|e| {
                        if let PulseEntry::ToolCall { id, name, .. } = e
                            && id == tool_call_id
                        {
                            return Some(name.clone());
                        }
                        None
                    })
                });

            let signal = self.tool_result_signal(
                tool_call_id,
                tool_name,
                output.clone(),
                is_error,
                UtcTimestamp::now(),
                evidence.clone(),
            );
            self.apply_doc_delta(signal);
        }
        self.publish_result_block(block, stream_delta_tx);
    }

    pub(super) fn publish_result_block(
        &self,
        block: StreamBlock,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let index = self
            .task_doc
            .as_ref()
            .and_then(|d| d.active_pulse.as_ref())
            .map(|a| a.entries.len().saturating_sub(1))
            .unwrap_or(0);

        emit_stream_update(
            stream_delta_tx,
            ConversationStreamUpdate::BlockStart {
                index,
                block: block.clone(),
            },
        );
        emit_stream_update(
            stream_delta_tx,
            ConversationStreamUpdate::BlockComplete { index },
        );
    }
}

pub(super) fn emit_stream_update(
    stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    update: ConversationStreamUpdate,
) {
    if let Some(tx) = stream_delta_tx {
        let _ = tx.send(update);
    }
}

pub(super) fn emit_text_update(
    stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    text: String,
) {
    emit_stream_update(stream_delta_tx, ConversationStreamUpdate::Delta(text));
}
