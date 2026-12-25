//! Page the original successful result in the task document. No second Git invocation,
//! parallel cache, on-disk spill file or model-specific parser is needed.
use super::{
    ConversationManager,
    history::{resolve_history_limits, truncate_for_history},
};
use crate::api::client::{ToolKind, tool_kind};
use crate::runtime::task_document::PulseEntry;
use anyhow::{Result, anyhow, ensure};
use serde_json::Value;

fn original(name: &str) -> bool {
    name != "git_output"
        && matches!(
            tool_kind(name),
            Some(ToolKind::GitRead | ToolKind::GitWrite)
        )
}

// Offsets are UTF-8 byte positions. The budget counts Unicode scalar values.
// Reserve space for the header and the optional text-protocol tool_result prefix.
const HEADER: usize = 160;
const PREFIX: usize = 32;
fn page(id: &str, start: usize, total: usize, remaining: &str, budget: usize) -> String {
    let room = budget.saturating_sub(HEADER);
    let end = remaining
        .char_indices()
        .nth(room)
        .map_or(remaining.len(), |(at, _)| at);
    let next = start + end;
    let hint = if next == total {
        "END".to_owned()
    } else {
        // A model that read only "next byte" went on with another tool. The call is named.
        format!("The rest: git_output with cursor {id}:{next}")
    };
    let header = format!("Git page {id}:{start}/{total} {hint}\n");
    debug_assert!(header.len() <= HEADER);
    header + &remaining[..end]
}

// A smaller admission budget must move the cursor back as well. Dropping the
// middle of a page would otherwise leave a permanent gap between responses.
pub(super) fn shrink(text: &str, budget: usize) -> String {
    if text.chars().count() <= budget {
        return text.into();
    }
    let parse = || {
        let (prefix, rest) = text.split_once("Git page ")?;
        if !(prefix.is_empty()
            || (prefix.starts_with("tool_result git_")
                && prefix.ends_with(": ")
                && prefix.len() <= PREFIX))
        {
            return None;
        }
        let (head, body) = rest.split_once('\n')?;
        let (range, _) = head.split_once(' ')?;
        let (id, offsets) = range.split_once(':')?;
        let (a, b) = offsets.split_once('/')?;
        let (start, total) = (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?);
        if !valid(id)
            || total > 999_999_999
            || start.checked_add(body.len())? > total
            || budget <= HEADER + prefix.len()
        {
            return None;
        }
        Some(format!(
            "{prefix}{}",
            page(id, start, total, body, budget - prefix.len())
        ))
    };
    parse().unwrap_or_else(|| truncate_for_history(text, budget))
}
fn valid(id: &str) -> bool {
    id.strip_prefix("tx_")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
impl ConversationManager {
    pub(super) fn history_for_call(
        &mut self,
        id: &str,
        name: &str,
        input: &Value,
        result: &Result<String>,
        structured: bool,
        limit: usize,
    ) -> String {
        if let Ok(text) = result {
            if name == "git_output" {
                return text.clone();
            }
            if original(name) && valid(id) {
                let budget = limit.saturating_sub(PREFIX);
                if text.len() > 300 || text.chars().count() > budget {
                    return page(id, 0, text.len(), text, budget);
                }
                // Avoid a long request preview displacing the result.
                let shown = self.format_tool_result_for_history(name, input, result, structured);
                if shown.chars().count() > budget.min(260) {
                    return page(id, 0, text.len(), text, budget);
                }
                return shown;
            }
        }
        let shown = self.format_tool_result_for_history(name, input, result, structured);
        match result {
            Ok(output) if name == "read_file" => self.page_of_read(id, input, output, shown, limit),
            _ => truncate_for_history(&shown, limit),
        }
    }
    pub(super) fn saved_git_output(&self, input: &Value) -> Result<String> {
        let (id, offset) = input["cursor"]
            .as_str()
            .and_then(|v| v.split_once(':'))
            .ok_or_else(|| anyhow!("Missing Git cursor"))?;
        ensure!(valid(id), "Invalid Git cursor");
        let offset = offset.parse::<usize>()?;
        let task = self.task_doc().ok_or_else(|| anyhow!("No active task"))?;
        let mut turns = task
            .active_pulse
            .iter()
            .map(|p| &p.entries)
            .chain(task.completed_turns.iter().rev().map(|p| &p.entries));
        let output = turns
            .find_map(|entries| {
                entries.iter().rev().find_map(|entry| match entry {
                    PulseEntry::ToolResult {
                        tool_call_id,
                        tool_name: Some(name),
                        output,
                        is_error: false,
                        ..
                    } if tool_call_id == id && original(name) => Some(output),
                    _ => None,
                })
            })
            .ok_or_else(|| {
                anyhow!("No saved successful native Git result for this cursor in this task")
            })?;
        ensure!(
            offset < output.len() && output.is_char_boundary(offset),
            "Invalid Git output offset"
        );
        let budget =
            resolve_history_limits(self.client.is_local_endpoint()).max_tool_result_history_chars;
        Ok(page(
            id,
            offset,
            output.len(),
            &output[offset..],
            budget.saturating_sub(PREFIX),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{client::ApiClient, mock_client::MockApiClient},
        tools::ToolOperator,
    };
    use serde_json::json;
    use std::sync::Arc;
    const ID: &str = "tx_0123456789abcdef0123456789abcdef";
    #[test]
    fn native_git_admission_rebuilds_the_cursor_at_a_unicode_boundary() {
        let full = "a中🦀".repeat(3500);
        for prefix in ["", "tool_result git_diff: "] {
            let mut result = format!("{prefix}{}", page(ID, 0, full.len(), &full, 2468));
            for chars in [1200, 600, 300, 200] {
                result = shrink(&result, chars);
                assert!(result.chars().count() <= chars);
                let (line, part) = result.split_once('\n').unwrap();
                assert!(!part.is_empty() && full.starts_with(part));
                assert!(line.ends_with(&format!("git_output with cursor {ID}:{}", part.len())));
            }
        }
    }
    #[test]
    fn native_git_saved_pages_are_scoped_and_repeatable() {
        let dir = tempfile::tempdir().unwrap();
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let mut m = ConversationManager::new_with_hooks(
            client,
            ToolOperator::new(dir.path().to_owned()),
            vec![],
        );
        m.ensure_task_doc();
        m.begin_turn_doc("git".into(), Default::default());
        let request = json!({"cursor":format!("{ID}:4")});
        assert!(m.saved_git_output(&request).is_err());
        for (name, error, ok) in [
            ("read_file", false, false),
            ("git_output", false, false),
            ("git_diff", true, false),
            ("git_commit", false, true),
            ("git_status", false, true),
            ("git_show", false, true),
            ("git_log", false, true),
            ("git_diff", false, true),
            ("git_add", false, true),
        ] {
            let entries = &mut m
                .task_doc
                .as_mut()
                .unwrap()
                .active_pulse
                .as_mut()
                .unwrap()
                .entries;
            entries.clear();
            entries.push(PulseEntry::ToolResult {
                step_id: 1,
                tool_call_id: ID.into(),
                tool_name: Some(name.into()),
                output: "🦀end".into(),
                is_error: error,
            });
            let reply = m.saved_git_output(&request);
            assert_eq!(reply.is_ok(), ok, "{name}");
            if let Ok(text) = reply {
                assert!(text.ends_with(" END\nend"));
                assert_eq!(text, m.saved_git_output(&request).unwrap());
            }
        }
        for offset in ["1", "7", "-1", "999999999", "not-an-offset"] {
            assert!(
                m.saved_git_output(&json!({"cursor":format!("{ID}:{offset}")}))
                    .is_err()
            );
        }
    }
}
