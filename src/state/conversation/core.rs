use super::super::stream_block::ToolStatus;
use super::comparisons::Compared;
use super::{
    ConversationManager, ConversationStreamUpdate, PulseToolPolicy, UndoCheckpoint, streaming::*,
    tools::*,
};
use crate::tool_evidence::Evidence;
use crate::tools::FilePage;
use crate::tools::memory::Room;
use crate::types::StreamChunkMetadata;
use anyhow::{Result, anyhow};
use futures::future::join_all;
use tokio::sync::mpsc;

pub(super) struct CompletedToolCall {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) input: serde_json::Value,
    pub(super) result: Result<String>,
    pub(super) rename_notice: Option<String>,
    pub(super) evidence: Option<Box<Evidence>>,
    pub(super) page: Option<Box<FilePage>>,
    pub(super) compared: Option<Compared>,
    pub(super) _room: Option<Room>,
}

/// What a call returned beside its text.
#[derive(Debug, Default)]
pub(super) struct Produced {
    pub(super) evidence: Option<Box<Evidence>>,
    pub(super) page: Option<Box<FilePage>>,
    pub(super) compared: Option<Compared>,
    /// For the text, until it is in the history.
    pub(super) room: Option<Room>,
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
            rename_notice: None,
            evidence: produced.evidence,
            page: produced.page,
            compared: produced.compared,
            _room: produced.room,
        }
    }
}

pub(super) fn emit_server_metadata_update(
    metadata: Option<&StreamChunkMetadata>,
    stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
) {
    let Some(metadata) = metadata else {
        return;
    };
    if metadata.prompt_progress.is_none() && metadata.timings.is_none() {
        return;
    }
    emit_stream_update(
        stream_delta_tx,
        ConversationStreamUpdate::ServerMetadata(Box::new(metadata.clone())),
    );
}

impl ConversationManager {
    pub(super) async fn execute_parallel_tool_round(
        &mut self,
        calls: &[&CheckedCall],
        original_user_input: &str,
        tool_timeout: std::time::Duration,
        use_structured_blocks: bool,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Vec<CompletedToolCall> {
        if use_structured_blocks {
            for call in calls {
                self.set_tool_call_status(call.id(), ToolStatus::Executing, stream_delta_tx);
            }
        }

        let mut undo_snapshots: std::collections::HashMap<String, UndoCheckpoint> =
            std::collections::HashMap::new();
        if self.undo_enabled {
            for call in calls {
                if let Some(checkpoint) = self.capture_undo_snapshot(call.name(), call.input()) {
                    undo_snapshots.insert(call.id().to_owned(), checkpoint);
                }
            }
        }

        let manager = &*self;
        let executions = calls.iter().map(|&call| async move {
            let (name, input) = (call.name(), call.input());
            let mut produced = Produced::default();
            let result = if let Some(message) = missing_read_only_location_prompt(name, input)
                .or_else(|| missing_mutating_location_prompt(name, input))
                .or_else(|| mutating_tool_read_only_conflict_prompt(original_user_input, name))
            {
                Err(anyhow!(message))
            } else {
                manager
                    .execute_with_evidence(&mut produced, call, tool_timeout, stream_delta_tx)
                    .await
            };
            CompletedToolCall::new(call.id(), name, input, result, produced)
        });

        let completed = join_all(executions).await;

        for call in &completed {
            if call.result.is_ok() {
                if let Some(cp) = undo_snapshots.remove(&call.id) {
                    self.push_undo_checkpoint(cp);
                }
            } else {
                // Snapshot was captured before the validation gate (read-only/mutating
                // location prompts, mutating-on-read-only conflicts). When the gate fires
                // the tool never runs, so dropping the snapshot prevents `/undo` from later
                // trying to restore a file that was never written.
                undo_snapshots.remove(&call.id);
            }
        }

        completed
    }

    pub async fn send_message(
        &mut self,
        content: String,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Result<String> {
        self.send_message_with_policy(content, stream_delta_tx, PulseToolPolicy::Default, None)
            .await
    }
}

#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
