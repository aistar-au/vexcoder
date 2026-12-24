//! Calls whose arguments the check refuses. Each may be corrected once: the next refused call of
//! the same tool is a failed correction, until a round in which every call was accepted.
use super::tools::routing::{missing_mutating_location_prompt, missing_read_only_location_prompt};
use super::{ConversationManager, ConversationStreamUpdate};
use crate::api::client::canonical_tool_name;
use crate::state::{StreamBlock, ToolStatus};
use crate::types::ContentBlock;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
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

/// The tool of each refused call, by its own name, and the reason.
pub(super) fn refused_tools<'a>(
    calls: &'a [ContentBlock],
    refused: &'a HashMap<String, String>,
) -> impl Iterator<Item = (&'a str, &'a String)> {
    calls.iter().filter_map(|call| match call {
        ContentBlock::ToolUse { id, name, .. } => {
            Some((canonical_tool_name(name), refused.get(id)?))
        }
        _ => None,
    })
}

/// Why the pulse ends, if one of these calls is a failed correction.
pub(super) fn wrong_again(
    calls: &[ContentBlock],
    refused: &HashMap<String, String>,
    before: &HashSet<String>,
) -> Option<String> {
    let (_, reason) = refused_tools(calls, refused).find(|(tool, _)| before.contains(*tool))?;
    Some(format!("Wrong tool arguments twice. {reason}"))
}

impl ConversationManager {
    /// Ends a round with a failed correction. No call of the round runs.
    pub(super) fn refuse_again(
        &mut self,
        calls: &[ContentBlock],
        refused: &HashMap<String, String>,
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        for call in calls {
            let ContentBlock::ToolUse { id, .. } = call else {
                continue;
            };
            self.set_tool_call_status(id, ToolStatus::Cancelled, updates);
            if let Some(reason) = refused.get(id) {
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
    }
}
