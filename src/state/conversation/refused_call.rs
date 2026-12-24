//! Calls whose arguments the check refuses. The model may correct them once, and again after
//! a round in which every call was accepted.
use super::tools::routing::{missing_mutating_location_prompt, missing_read_only_location_prompt};
use super::{ConversationManager, ConversationStreamUpdate};
use crate::state::{StreamBlock, ToolStatus};
use crate::types::ContentBlock;
use serde_json::Value;
use std::collections::HashMap;
use tokio::sync::mpsc;

/// What the model is told about a call that closed without one whole JSON object.
pub(super) fn broken_arguments(tool: &str) -> String {
    format!(
        "{tool} did not run: incomplete_tool_arguments: its arguments were broken, not one whole JSON object"
    )
}

/// A path that is not there gets the longer text, before all that the check found.
pub(super) fn with_missing_path(
    tool: &str,
    input: &Value,
    reason: Option<String>,
) -> Option<String> {
    let missing = missing_read_only_location_prompt(tool, input)
        .or_else(|| missing_mutating_location_prompt(tool, input));
    match (missing, reason) {
        (Some(missing), Some(reason)) => Some(format!("{missing} {reason}")),
        (missing, reason) => missing.or(reason),
    }
}

impl ConversationManager {
    /// Ends a round with refused calls right after another one. No call of the round runs.
    /// Gives the reason why the pulse ends.
    pub(super) fn refuse_again(
        &mut self,
        calls: &[ContentBlock],
        refused: &HashMap<String, String>,
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> String {
        let mut first = None;
        for call in calls {
            let ContentBlock::ToolUse { id, .. } = call else {
                continue;
            };
            self.set_tool_call_status(id, ToolStatus::Cancelled, updates);
            if let Some(reason) = refused.get(id) {
                first.get_or_insert(reason);
                self.push_tool_result_block(
                    StreamBlock::ToolResult {
                        evidence: None,
                        tool_call_id: id.clone(),
                        output: reason.clone(),
                        is_error: true,
                    },
                    updates,
                );
            }
        }
        let reason = first.map_or("", String::as_str);
        format!("Wrong tool arguments twice in a row. {reason}")
    }
}
