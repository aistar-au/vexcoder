//! What leaves the prompt first when the window is full: the results of old reads, then the calls of
//! those reads. The calls that changed something stay as the model wrote them. A small model that
//! lost them began its task again, whatever a note said.
use super::admission::counted_message;
use crate::api::client::is_readonly_tool;
use crate::runtime::token_count::token_count;
use crate::types::{ApiMessage, Content, ContentBlock};
use std::collections::HashSet;

pub(super) const CLEARED: &str = "[This result was removed to make room.]";

/// The reads of the file that the newest edit left unchanged, the newest first, as many as fit in
/// `room` tokens. The next attempt has to copy its lines from them, so a cut keeps them.
pub(super) fn reads_of_failed_edit(
    before: &[ApiMessage],
    newest: &[ApiMessage],
    mut room: usize,
) -> HashSet<String> {
    let blocks = |message: &ApiMessage| match &message.content {
        Content::Blocks(blocks) => blocks.clone(),
        Content::Text(_) => Vec::new(),
    };
    let failed: HashSet<String> = newest
        .iter()
        .flat_map(blocks)
        .filter_map(|block| match block {
            ContentBlock::ToolResult {
                tool_use_id,
                is_error: true,
                ..
            } => Some(tool_use_id),
            _ => None,
        })
        .collect();
    let paths: Vec<_> = newest
        .iter()
        .flat_map(blocks)
        .filter_map(|block| match block {
            ContentBlock::ToolUse {
                id, name, input, ..
            } if failed.contains(&id) && matches!(name.as_str(), "apply_patch" | "edit_file") => {
                input.get("path").cloned()
            }
            _ => None,
        })
        .collect();
    let mut kept = HashSet::new();
    for exchange in exchanges(before)
        .rev()
        .filter(|exchange| exchange.len() > 1)
    {
        let same_file = blocks(&exchange[0]).iter().any(|block| {
            matches!(block, ContentBlock::ToolUse { name, input, .. }
                if name == "read_file"
                    && input.get("path").is_some_and(|path| paths.contains(path)))
        });
        let size = exchange.iter().map(counted_message).sum::<usize>();
        if !same_file
            || !only_reads(&exchange[0])
            || exchange.iter().any(was_cleared)
            || size > room
        {
            continue;
        }
        room -= size;
        kept.extend(blocks(&exchange[0]).iter().filter_map(call_id));
    }
    kept
}

/// Each reply with what follows it up to the next one: its results, and any notice.
pub(super) fn exchanges(messages: &[ApiMessage]) -> impl DoubleEndedIterator<Item = &[ApiMessage]> {
    messages.chunk_by(|_, next| next.role != "assistant")
}

fn call_id(block: &ContentBlock) -> Option<String> {
    match block {
        ContentBlock::ToolUse { id, .. } => Some(id.clone()),
        _ => None,
    }
}

fn holds(message: &ApiMessage, kept: &HashSet<String>) -> bool {
    matches!(&message.content, Content::Blocks(blocks)
        if blocks.iter().filter_map(call_id).any(|id| kept.contains(&id)))
}

/// Clears results, the oldest first, until `surplus` tokens are won. A failure is short and says
/// what not to do again. Reads in `kept` stay. Returns the tokens that are won and the first message that changed.
pub(super) fn clear_old_reads(
    messages: &mut [ApiMessage],
    surplus: usize,
    kept: &HashSet<String>,
) -> (usize, Option<usize>) {
    let (mut won, mut start, mut reads) = (0, None, HashSet::new());
    let short = token_count(CLEARED);
    for (at, message) in messages.iter_mut().enumerate() {
        let Content::Blocks(blocks) = &mut message.content else {
            continue;
        };
        for block in blocks {
            match block {
                ContentBlock::ToolUse { id, name, .. } if is_readonly_tool(name) => {
                    reads.insert(id.clone());
                }
                ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error: false,
                } if won < surplus
                    && reads.contains(tool_use_id)
                    && !kept.contains(tool_use_id) =>
                {
                    let tokens = token_count(content);
                    if tokens > short {
                        won += tokens - short;
                        *content = CLEARED.into();
                        start.get_or_insert(at);
                    }
                }
                _ => {}
            }
        }
    }
    (won, start)
}

/// Removes exchanges that only read, the oldest first, until `surplus` tokens are won. Those that an
/// earlier cut cleared go in any case, or their calls would fill the window. Returns the tokens
/// that are won and what was removed.
pub(super) fn remove_old_reads(
    messages: &mut Vec<ApiMessage>,
    surplus: usize,
    kept: &HashSet<String>,
) -> (usize, Vec<ApiMessage>) {
    let (mut won, mut at, mut removed) = (0, 0, Vec::new());
    while at < messages.len() {
        let next = (at + 1..messages.len()).find(|index| messages[*index].role == "assistant");
        let end = next.unwrap_or(messages.len());
        let old = won < surplus || messages[at..end].iter().any(was_cleared);
        if old && only_reads(&messages[at]) && !holds(&messages[at], kept) {
            won += messages[at..end].iter().map(counted_message).sum::<usize>();
            removed.extend(messages.drain(at..end));
        } else {
            at = end;
        }
    }
    (won, removed)
}

fn only_reads(message: &ApiMessage) -> bool {
    let Content::Blocks(blocks) = &message.content else {
        return false;
    };
    let mut calls = blocks.iter().filter_map(|block| match block {
        ContentBlock::ToolUse { name, .. } => Some(is_readonly_tool(name)),
        _ => None,
    });
    calls
        .next()
        .is_some_and(|first| first && calls.all(|read| read))
}

fn was_cleared(message: &ApiMessage) -> bool {
    let Content::Blocks(blocks) = &message.content else {
        return false;
    };
    let cleared = |block: &ContentBlock| matches!(block, ContentBlock::ToolResult { content, .. } if content == CLEARED);
    blocks.iter().any(cleared)
}
