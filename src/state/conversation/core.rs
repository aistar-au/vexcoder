use super::super::stream_block::ToolStatus;
use super::{ConversationManager, PulseToolPolicy, UndoCheckpoint, tools::*};
use crate::runtime::UiUpdate;
use crate::tool_evidence::Evidence;
use crate::tools::FilePage;
use crate::types::ContentBlock;
use anyhow::{Result, anyhow};
use futures::future::join_all;
use tokio::sync::mpsc;

pub(super) struct CompletedToolCall {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) input: serde_json::Value,
    pub(super) result: Result<String>,
    pub(super) evidence: Option<Box<Evidence>>,
    pub(super) page: Option<Box<FilePage>>,
}

/// What a call returned beside its text.
#[derive(Debug, Default)]
pub(super) struct Produced {
    pub(super) evidence: Option<Box<Evidence>>,
    pub(super) page: Option<Box<FilePage>>,
}

impl CompletedToolCall {
    pub(super) fn new(
        id: &str,
        name: &str,
        input: &serde_json::Value,
        result: Result<String>,
        produced: Produced,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            input: input.clone(),
            result,
            evidence: produced.evidence,
            page: produced.page,
        }
    }

    /// The file that it read and the first line.
    pub(super) fn place_of_read(&self) -> Option<(String, Option<u64>)> {
        if self.name != "read_file" || self.result.is_err() {
            return None;
        }
        let path = self.page.as_ref().map(|page| page.path.as_str());
        let path = path.or_else(|| self.input["path"].as_str())?;
        Some((path.into(), self.input["offset"].as_u64()))
    }
}

impl ConversationManager {
    pub(super) async fn execute_parallel_tool_round(
        &mut self,
        blocks: &[ContentBlock],
        tool_timeout: std::time::Duration,
        use_structured_blocks: bool,
        stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> Vec<CompletedToolCall> {
        if use_structured_blocks {
            for block in blocks {
                if let ContentBlock::ToolUse { id, .. } = block {
                    self.set_tool_call_status(id, ToolStatus::Executing, stream_delta_tx);
                }
            }
        }

        let mut undo_snapshots: std::collections::HashMap<String, UndoCheckpoint> =
            std::collections::HashMap::new();
        if self.undo_enabled {
            for block in blocks {
                if let ContentBlock::ToolUse {
                    id, name, input, ..
                } = block
                    && let Some(checkpoint) = self.capture_undo_snapshot(name, input)
                {
                    undo_snapshots.insert(id.clone(), checkpoint);
                }
            }
        }

        let manager = &*self;
        let executions = blocks
            .iter()
            .filter_map(|block| {
                let ContentBlock::ToolUse {
                    id, name, input, ..
                } = block
                else {
                    return None;
                };
                Some(async move {
                    let mut produced = Produced::default();
                    let missing = missing_read_only_location_prompt(name, input)
                        .or_else(|| missing_mutating_location_prompt(name, input));
                    let result = match missing {
                        Some(message) => Err(anyhow!(message)),
                        None => {
                            let out = &mut produced;
                            manager
                                .execute(out, name, input, tool_timeout, stream_delta_tx)
                                .await
                        }
                    };
                    CompletedToolCall::new(id, name, input, result, produced)
                })
            })
            .collect::<Vec<_>>();

        let completed = join_all(executions).await;

        for call in &completed {
            if call.result.is_ok() {
                if let Some(cp) = undo_snapshots.remove(&call.id) {
                    self.push_undo_checkpoint(cp);
                }
            } else {
                // Snapshot was captured before the validation gate (read-only/mutating
                // location prompts). When the gate fires the tool never runs, so dropping the
                // snapshot prevents `/undo` from later trying to restore a file that was never
                // written.
                undo_snapshots.remove(&call.id);
            }
        }

        completed
    }

    pub async fn send_message(
        &mut self,
        content: String,
        stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> Result<String> {
        self.send_message_with_policy(content, stream_delta_tx, PulseToolPolicy::Default, None)
            .await
    }
}

#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
