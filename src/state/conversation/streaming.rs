use super::super::stream_block::{StreamBlock, ToolStatus};
use super::{ConversationManager, ConversationStreamUpdate};
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::task_document::{AssistantPhase, PulseEntry};
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::tokio::sync::mpsc;
use crate::tool_evidence::{Evidence, Source};

const MAX_INLINE_PAD_GAP: usize = 2048;
/// The block of a text that the runtime says itself. No provider block has this index.
pub(super) const OWN_TEXT_INDEX: usize = 1_000_000;

impl ConversationManager {
    pub(super) fn emit_stream_block_start_update(
        &mut self,
        index: usize,
        block: StreamBlock,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let gap = index.saturating_sub(self.current_round_stream_block_count);
        if gap <= MAX_INLINE_PAD_GAP {
            while self.current_round_stream_block_count < index {
                let pad_index = self.current_round_stream_block_count;
                let placeholder = StreamBlock::Thinking {
                    content: String::new(),
                    collapsed: true,
                };
                let block = placeholder.clone();
                let index = pad_index;
                self.publish(
                    RuntimeSignal::TranscriptBlockStart { index, block },
                    stream_delta_tx,
                );
                self.current_round_stream_block_count += 1;
                emit_stream_update(
                    stream_delta_tx,
                    ConversationStreamUpdate::BlockStart {
                        index: pad_index,
                        block: placeholder,
                    },
                );
            }
        }

        self.current_round_stream_block_count = index + 1;
        self.publish_block(index, block.clone(), stream_delta_tx);
        emit_stream_update(
            stream_delta_tx,
            ConversationStreamUpdate::BlockStart { index, block },
        );
    }

    /// The text of a block follows its start, so each surface gets it one way only.
    fn publish_block(
        &mut self,
        index: usize,
        mut block: StreamBlock,
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let delta = match &mut block {
            StreamBlock::Thinking { content, .. } | StreamBlock::FinalText { content } => {
                std::mem::take(content)
            }
            _ => String::new(),
        };
        self.publish(
            RuntimeSignal::TranscriptBlockStart { index, block },
            updates,
        );
        if !delta.is_empty() {
            self.publish(
                RuntimeSignal::TranscriptBlockDelta { index, delta },
                updates,
            );
        }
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
        evidence: Option<Box<Evidence>>,
    ) -> RuntimeSignal {
        let completed_at_value = completed_at.wire_millis();
        let (started_at, duration_ms) = self.take_tool_call_timing(tool_call_id, completed_at);
        let evidence = evidence
            .or_else(|| Some(Evidence::text(Source::Builtin, output.clone(), is_error).into()));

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

    pub(super) fn upsert_turn_block(
        &mut self,
        index: usize,
        block: StreamBlock,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        self.emit_stream_block_start_update(index, block, stream_delta_tx);
    }

    pub(super) fn append_text_delta(
        &mut self,
        index: usize,
        text: &str,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> String {
        let (delta, found_entry) = {
            let doc_opt = self.task_doc.as_ref();
            match doc_opt.and_then(|d| d.active_pulse.as_ref()) {
                Some(active) => {
                    let maybe_block = active.entries.iter().rev().find_map(|entry| {
                        if let PulseEntry::AssistantBlock { block, .. } = entry
                            && block.block_index == index
                        {
                            return Some(block);
                        }
                        None
                    });
                    match maybe_block {
                        Some(block_entry) => {
                            let d = crate::state::transcript_delta::bounded_incremental_suffix(
                                &block_entry.content,
                                text,
                            );
                            (d, true)
                        }
                        None => (String::new(), false),
                    }
                }
                None => (String::new(), false),
            }
        };

        if !found_entry {
            self.upsert_turn_block(
                index,
                StreamBlock::Thinking {
                    content: text.to_string(),
                    collapsed: false,
                },
                stream_delta_tx,
            );
            return text.to_string();
        }

        if delta.is_empty() {
            return String::new();
        }

        let signal = RuntimeSignal::TranscriptBlockDelta {
            index,
            delta: delta.clone(),
        };
        self.publish(signal, stream_delta_tx);

        emit_stream_update(
            stream_delta_tx,
            ConversationStreamUpdate::BlockDelta {
                index,
                delta: delta.clone(),
            },
        );

        delta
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
            self.publish_block(index, block.clone(), stream_delta_tx);
            let tool_call_id = tool_call_id.to_string();
            self.publish(
                RuntimeSignal::ToolCallStatusUpdated {
                    tool_call_id,
                    status,
                },
                stream_delta_tx,
            );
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
        let entries = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
            .map_or(&[][..], |active| &active.entries);
        let index = entries.len();
        if let StreamBlock::ToolResult {
            ref evidence,
            ref tool_call_id,
            ref output,
            is_error,
        } = block
        {
            let tool_name = entries.iter().rev().find_map(|entry| match entry {
                PulseEntry::ToolCall { id, name, .. } if id == tool_call_id => Some(name.clone()),
                _ => None,
            });
            let signal = self.tool_result_signal(
                tool_call_id,
                tool_name,
                output.clone(),
                is_error,
                UtcTimestamp::now(),
                evidence.clone(),
            );
            self.publish_block(index, block.clone(), stream_delta_tx);
            self.publish(signal, stream_delta_tx);
            let complete = RuntimeSignal::TranscriptBlockComplete { index };
            self.publish(complete, stream_delta_tx);
        }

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

    pub(super) fn promote_thinking_blocks_to_final_text(
        &mut self,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let round_start = self.current_round_entry_start;

        let promotions: Vec<usize> = {
            let Some(doc) = self.task_doc.as_ref() else {
                return;
            };
            let Some(active) = doc.active_pulse.as_ref() else {
                return;
            };
            active.entries[round_start..]
                .iter()
                .filter_map(|entry| {
                    if let PulseEntry::AssistantBlock { block, .. } = entry
                        && block.phase == AssistantPhase::Thinking
                        && !block.collapsed
                    {
                        return Some(block.block_index);
                    }
                    None
                })
                .collect()
        };

        for block_index in promotions {
            let signal = RuntimeSignal::TranscriptBlockPhaseUpdated {
                index: block_index,
                phase: AssistantPhase::Final,
                streaming: false,
            };
            self.publish(signal, stream_delta_tx);

            emit_stream_update(
                stream_delta_tx,
                ConversationStreamUpdate::BlockStart {
                    index: block_index,
                    block: StreamBlock::FinalText {
                        content: String::new(),
                    },
                },
            );
        }
    }

    /// Shows a text that the runtime says itself. It is not in the document of the conversation,
    /// whose length numbers the blocks.
    pub(super) fn say(
        &mut self,
        text: &str,
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let index = OWN_TEXT_INDEX + self.own_texts;
        self.own_texts += 1;
        let content = String::new();
        let delta = text.to_string();
        let block = StreamBlock::FinalText { content };
        for signal in [
            RuntimeSignal::TranscriptBlockStart { index, block },
            RuntimeSignal::TranscriptBlockDelta { index, delta },
            RuntimeSignal::TranscriptBlockComplete { index },
        ] {
            emit_stream_update(updates, ConversationStreamUpdate::Signal(signal.into()));
        }
        emit_stream_update(updates, ConversationStreamUpdate::Delta(text.into()));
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
