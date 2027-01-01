pub(super) use super::*;
pub(super) use crate::api::{ApiClient, mock_client::MockApiClient};
#[cfg(not(windows))]
pub(super) use crate::config::{HookConfig, HookOnFail, HookTrigger};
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
mod authority;
mod comparisons;
mod known_reads;
mod old_reads;
mod read_cursor;
mod read_evidence;
mod read_pages;
mod read_pressure;
mod reading;
mod result_pages;
mod result_provenance;
mod result_receipts;
mod result_retry;
mod result_rewrites;
mod result_storage;
mod two_readers;
mod two_workspaces;

mod approval;
mod call_bindings;
mod edit_location_probe;
mod git_output;
mod git_output_max;
mod git_tools;
mod history;
mod hooks;
mod read_file_guard;
mod setup;
mod streaming;
mod tool_evidence;
mod tool_execution;
mod undo;
mod write_aliases;
mod write_guards;
mod write_moves;
mod write_protection;
mod write_recovery;
mod write_result;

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
