pub(super) use super::*;
pub(super) use crate::api::{ApiClient, mock_client::MockApiClient};
#[cfg(not(windows))]
pub(super) use crate::config::{HookConfig, HookOnFail, HookTrigger};
pub(super) use crate::runtime::UiUpdate;
pub(super) use crate::tools::ToolOperator;
pub(super) use crate::types::{ApiMessage, Content, ContentBlock};
pub(super) use anyhow::Result;
pub(super) use serde_json::json;
pub(super) use std::collections::HashMap;
pub(super) use std::path::Path;
pub(super) use std::sync::Arc;
pub(super) use std::time::Duration;
pub(super) use tempfile::TempDir;
pub(super) use tokio::sync::mpsc;

mod abandon;
mod approval;
mod broken_arguments;
mod call_records;
mod code_fences;
mod comparisons;
mod corrected_arguments;
mod cut_answers;
mod edit_location_probe;
mod history;
mod hooks;
mod known_reads;
mod large_files;
mod model_switch;
mod old_reads;
mod patch_commands;
mod patches;
mod read_cursor;
mod read_evidence;
mod read_file_guard;
mod read_pages;
mod reading;
mod refused_tools;
mod repeated_text;
mod setup;
mod signals;
mod streaming;
mod tool_evidence;
mod tool_execution;
mod two_readers;
mod two_workspaces;
mod undo;
mod workspace_index;
mod write_guards;

use setup::*;

/// The next admission has to cut, as after a refusal by the server.
fn put_under_pressure(manager: &mut ConversationManager) {
    for message in &mut manager.api_messages {
        if let Content::Text(text) = &mut message.content
            && !text.ends_with(" word")
        {
            text.push_str(&" word".repeat(60));
        }
    }
    let now = manager.client.fixed_prompt_tokens() + manager.counted_history();
    manager.refused_prompt = Some(now);
}
