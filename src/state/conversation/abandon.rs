//! Recover only the calls of the interrupted round. Keep the same boundary for repeat checks.
use super::comparisons::COMPARE;
use super::history::{resolve_history_limits, resolve_max_tool_rounds, truncate_for_history};
use super::results::{NO_CHANGES, without_cursor};
use super::{ConversationManager, ConversationStreamUpdate};
use crate::api::client::is_readonly_tool;
use crate::runtime::{PulseEntry, PulseOutcome};
use crate::state::ToolStatus;
use crate::types::{ApiMessage, Content, ContentBlock};
use crate::usage::PulseTokens;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use tokio_util::sync::CancellationToken;

impl ConversationManager {
    /// Cancellation waits for the current calls to publish their file results.
    /// A previous worker may still hold the workspace after reporting uncertainty.
    pub(crate) fn start_file_turn(&mut self, token: CancellationToken) -> Arc<RwLock<()>> {
        self.set_cancel(token);
        self.file_results = Default::default();
        Arc::clone(&self.file_results)
    }

    pub(crate) fn set_cancel(&mut self, token: CancellationToken) -> Arc<RwLock<()>> {
        self.cancel = token;
        Arc::clone(&self.file_tools)
    }

    pub(crate) fn pulse_limit(&self) -> Option<u32> {
        let last = self.task_doc()?.completed_turns.last()?;
        matches!(last.outcome, PulseOutcome::MaxTurnsReached)
            .then(|| resolve_max_tool_rounds(self.client.is_local_endpoint()) as u32)
    }

    /// Once cancelled, wait for the supervisor to join the worker. No new call may start.
    pub(super) async fn unless_cancelled(&self) {
        if self.cancel.is_cancelled() {
            std::future::pending().await
        }
    }

    pub(super) fn advance_round_start(&mut self) {
        self.current_round_entry_start = self
            .task_doc
            .as_ref()
            .and_then(|d| d.active_pulse.as_ref())
            .map(|t| t.entries.len())
            .unwrap_or(0);
    }

    /// Recover the unfinished round before moving its entries to completed turns.
    pub(crate) fn abandon_pulse(
        &mut self,
        outcome: PulseOutcome,
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) {
        let Some(active) = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
        else {
            return;
        };
        let reason = if matches!(outcome, PulseOutcome::Cancelled) {
            "Cancelled"
        } else {
            "Worker failed"
        };
        let entries = active
            .entries
            .get(self.current_round_entry_start..)
            .unwrap_or_default();
        let open_calls: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry {
                PulseEntry::ToolCall {
                    id,
                    status:
                        ToolStatus::Pending | ToolStatus::WaitingApproval | ToolStatus::Executing,
                    ..
                } => Some(id.clone()),
                _ => None,
            })
            .collect();
        let limit =
            resolve_history_limits(self.client.is_local_endpoint()).max_tool_result_history_chars;
        let reply_for = |id: &str| {
            // Stop at this call's start. Never reuse a result from an older call.
            let latest = entries.iter().rev().find(|entry| match entry {
                PulseEntry::ToolResult { tool_call_id, .. } => tool_call_id == id,
                PulseEntry::ToolCall { id: call_id, .. } => call_id == id,
                _ => false,
            });
            match latest {
                Some(PulseEntry::ToolResult {
                    output, is_error, ..
                }) => {
                    let read = (!is_error).then(|| self.text_of_read(id)).flatten();
                    let text = read.unwrap_or_else(|| truncate_for_history(output, limit));
                    (text, *is_error)
                }
                Some(PulseEntry::ToolCall {
                    status: ToolStatus::Pending | ToolStatus::WaitingApproval,
                    ..
                }) => (format!("{reason} before execution"), true),
                _ => (
                    format!(
                        "{reason} during execution, outcome unknown. Verify effects before retrying."
                    ),
                    true,
                ),
            }
        };
        if let Some(last) = self.api_messages.last()
            && last.role == "assistant"
        {
            let reply = match &last.content {
                Content::Blocks(blocks) => {
                    let mut answers = Vec::new();
                    for block in blocks {
                        if let ContentBlock::ToolUse { id, .. } = block {
                            let (content, is_error) = reply_for(id);
                            answers.push(ContentBlock::ToolResult {
                                tool_use_id: id.clone(),
                                content,
                                is_error,
                            });
                        }
                    }
                    (!answers.is_empty()).then_some(Content::Blocks(answers))
                }
                Content::Text(_) => {
                    // Written calls have no IDs in history. Use this round's recorded
                    // starts in order and never interpret assistant prose as a call.
                    let mut answers = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    for entry in entries {
                        if let PulseEntry::ToolCall { id, name, .. } = entry
                            && seen.insert(id)
                        {
                            let (output, is_error) = reply_for(id);
                            let kind = if is_error {
                                "tool_error"
                            } else {
                                "tool_result"
                            };
                            answers.push(truncate_for_history(
                                &format!("{kind} {name}:\n{output}"),
                                limit,
                            ));
                        }
                    }
                    (!answers.is_empty()).then(|| Content::Text(answers.join("\n\n")))
                }
            };
            if let Some(content) = reply {
                self.api_messages.push(ApiMessage {
                    role: "user".to_string(),
                    content,
                    cache_hint: None,
                });
            }
        }
        if matches!(outcome, PulseOutcome::Cancelled) {
            for id in open_calls {
                self.set_tool_call_status(&id, ToolStatus::Cancelled, updates);
            }
        }
        self.finish_turn_doc(outcome, PulseTokens::default());
    }

    /// Called when results leave the prompt. The model may read them again: that is no repeat.
    pub(super) fn results_left_the_prompt(&mut self) {
        self.progress_start = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
            .map_or(0, |pulse| pulse.entries.len());
    }

    /// True when a call of this round has a result that the same call did not have
    /// before in this pulse. A read is compared only with reads since results last left the
    /// prompt. Reads the document and compares whole entries. Call IDs, times and durations
    /// take no part.
    pub(super) fn round_made_progress(&self) -> bool {
        let Some(pulse) = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
        else {
            return true;
        };
        let start = self.current_round_entry_start.min(pulse.entries.len());
        let result_after = |position: usize, id: &str| {
            pulse.entries[position..]
                .iter()
                .find_map(|entry| match entry {
                    PulseEntry::ToolResult {
                        tool_call_id,
                        output,
                        is_error,
                        ..
                    } if tool_call_id == id => Some((output, is_error)),
                    _ => None,
                })
        };
        let calls = |from: usize, to: usize| {
            pulse.entries[from..to].iter().enumerate().filter_map(
                move |(offset, entry)| match entry {
                    PulseEntry::ToolCall {
                        id, name, input, ..
                    } => Some((from + offset, id, name, input)),
                    _ => None,
                },
            )
        };
        calls(start, pulse.entries.len()).any(|(position, id, name, input)| {
            let result = result_after(position, id);
            let from = match is_readonly_tool(name) {
                true => self.progress_start.min(position),
                false => 0,
            };
            !calls(from, position).any(|(earlier, old_id, old_name, old_input)| {
                old_name == name
                    && old_input == input
                    && same_result(name, result_after(earlier, old_id), result)
            })
        })
    }
}

type ToolOutput<'a> = Option<(&'a String, &'a bool)>;

/// The next cursor of a read has the name of its own call. A read whose text is in the prompt
/// already brings nothing, however that is said.
fn same_result(tool: &str, old: ToolOutput<'_>, new: ToolOutput<'_>) -> bool {
    match (old, new) {
        (Some((_, false)), Some((new, false)))
            if tool == "read_file" && new.starts_with(NO_CHANGES) =>
        {
            true
        }
        (Some((old, false)), Some((new, false))) if matches!(tool, "read_file" | COMPARE) => {
            without_cursor(old) == without_cursor(new)
        }
        _ => old == new,
    }
}
