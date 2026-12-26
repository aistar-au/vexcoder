//! Admits a request only when it fits the window. History is cut here and nowhere else, and
//! only when the prompt would not fit: an unchanged start of the prompt is read once.
use super::ConversationManager;
use super::history::message_contains_tool_result;
use super::old_reads::{clear_old_reads, remove_old_reads};
use super::prompt_log::RewriteCause::BudgetPrune;
use super::tools::tool_input_preview;
use crate::api::client::is_readonly_tool;
use crate::runtime::policy::is_runtime_instruction;
use crate::runtime::token_budget::ContextExceeded;
use crate::runtime::token_count::token_count;
use crate::types::{ApiMessage, Content, ContentBlock};
use anyhow::Result;

const NOTE: &str = "\n\n[removed from this conversation to make room]\n";
const OLDER: &str = "- older entries are left out. Look at the files before a change.";
const NOTE_ENTRIES: usize = 40;
/// The newest of them. The note is part of every later request.
const NOTE_READS: usize = 12;
const ENTRY_CHARS: usize = 160;
/// Enough to know the command again. A long script is not worth its tokens in every request.
const COMMAND_CHARS: usize = 48;
/// Of a line that a change wrote.
const CHANGE_CHARS: usize = 80;
const READ_REMOVED: &str = "-> result removed";
/// Tokens that a chat template adds around one message.
const MESSAGE_FRAME: usize = 6;

pub(super) struct Admitted {
    /// Where the question of the pulse is now.
    pub question: usize,
    /// Local count of the prompt.
    pub counted: usize,
    /// The same in tokens of the model.
    pub prompt: usize,
    /// Messages before and after a cut. The same number when only old results were cleared.
    pub cut: Option<(usize, usize)>,
}

impl ConversationManager {
    /// `wanted` is the room that the answer should have. Old exchanges are removed for it,
    /// but the request is also sent when it cannot have that much.
    pub(super) fn admit_request(&mut self, question: usize, wanted: usize) -> Result<Admitted> {
        #[cfg(test)]
        let observed = super::observations::before(self);
        let budget = self.client.budget();
        if budget.known && budget.window < 2048 {
            anyhow::bail!("context_too_small: the server window is below 2048 tokens");
        }
        let fixed = self.client.fixed_prompt_tokens();
        let mut limit = self.token_ratio.counted_tokens(budget.prompt);
        if let Some(refused) = self.refused_prompt {
            limit = limit.min(refused.saturating_sub(1));
        }
        let before = self.api_messages.len();
        let (mut question, mut cleared) = (question, false);
        let mut history = self.counted_history();
        let more = wanted.min(budget.window / 2).saturating_sub(budget.output);
        let roomy = self
            .token_ratio
            .counted_tokens(budget.prompt.saturating_sub(more));
        // Repair stale references once. On a cut, do it after pruning so an
        // in-place clear cannot be counted as an earlier removal in the same pass.
        if fixed + history <= limit.min(roomy) {
            cleared = self.follow_known_reads();
            if cleared {
                self.results_left_the_prompt();
            }
            history = self.counted_history();
        }
        if more > 0 && fixed + history > roomy {
            (question, cleared) = self.cut_history(question, roomy.saturating_sub(fixed));
            history = self.counted_history();
        }
        if fixed + history > limit {
            let also;
            (question, also) = self.cut_history(question, limit.saturating_sub(fixed));
            cleared |= also;
            history = self.counted_history();
            if fixed + history > limit {
                self.rewrite_history(BudgetPrune, question..question + 1, |this| {
                    forget_earlier_requests(&mut this.api_messages[question]);
                });
                history = self.counted_history();
            }
            for chars in [1_200, 600, 300] {
                if fixed + history <= limit {
                    break;
                }
                self.shorten_new_results(question, chars);
                history = self.counted_history();
            }
            self.rewrite_history(BudgetPrune, question..question + 1, |this| {
                while fixed + history > limit
                    && forget_oldest_entry(&mut this.api_messages[question])
                {
                    history = this.counted_history();
                }
            });
            let certain = budget.known || self.refused_prompt.is_some();
            if certain && fixed + history > limit {
                let tokens = |counted| self.token_ratio.model_tokens(counted);
                let message = format!(
                    "context_too_small: the question and the newest results need {} tokens, the instructions and tools {}. The window of {} tokens has room for {} together and keeps {} for the answer. Nothing was sent. Start the model server with a larger window, or ask for less at once.",
                    tokens(history),
                    tokens(fixed),
                    budget.window,
                    tokens(limit),
                    budget.output
                );
                anyhow::bail!(message);
            }
        }
        let after = self.api_messages.len();
        let cut = (cleared || after != before).then_some((before, after));
        self.prompt_log.window_cuts += usize::from(cut.is_some());
        #[cfg(test)]
        super::observations::admitted(self, observed, cut);
        Ok(Admitted {
            question,
            counted: fixed + history,
            prompt: self.token_ratio.model_tokens(fixed + history),
            cut,
        })
    }

    /// The server refused a prompt of this length. A prompt that long is never sent again.
    pub(super) fn learn_from_refusal(&mut self, error: &anyhow::Error, counted: usize) {
        if let Some(exceeded) = error
            .downcast_ref::<ContextExceeded>()
            .copied()
            .or_else(|| ContextExceeded::from_body(&error.to_string()))
        {
            self.client.learn_window(exceeded.n_ctx);
            self.token_ratio.observe(exceeded.n_prompt_tokens, counted);
        }
        self.refused_prompt = Some(counted);
    }

    pub(super) fn counted_history(&self) -> usize {
        self.api_messages.iter().map(counted_message).sum()
    }

    /// Old reads go first, and whole exchanges, the oldest first, when that gives too little. Half
    /// of the free room is free again then, so the next cut is far away. The question and the
    /// newest exchange stay. Returns where the question is, and whether anything was removed.
    fn cut_history(&mut self, question: usize, room: usize) -> (usize, bool) {
        let messages = &self.api_messages;
        let is_reply = |index: &usize| messages[*index].role == "assistant";
        let newest = (question + 1..messages.len())
            .rfind(is_reply)
            .unwrap_or(messages.len());
        let count = |part: &[ApiMessage]| part.iter().map(counted_message).sum::<usize>();
        let kept = counted_message(&messages[question]) + count(&messages[newest..]);
        let target = kept + room.saturating_sub(kept) / 2;
        let total = count(messages);
        tracing::debug!(room, kept, target, total, "history cut");

        // Earlier pulses.
        let asks = |index: &usize| {
            let message = &messages[*index];
            message.role == "user"
                && !message_contains_tool_result(message)
                && !matches!(&message.content, Content::Text(text) if is_runtime_instruction(text))
        };
        let earlier = (0..question)
            .filter(asks)
            .chain([question])
            .find(|end| total - count(&messages[..*end]) <= target)
            .unwrap_or(question);
        let total = total - count(&messages[..earlier]);
        // This pulse without its newest exchange.
        let first = question + 1;
        let newest = newest.max(first);
        let mut part = messages[first..newest].to_vec();
        let surplus = total.saturating_sub(target);
        let (mut won, mut removed) = match surplus {
            0 => (0, Vec::new()),
            _ => remove_old_reads(&mut part, 0),
        };
        let (more, start) = clear_old_reads(&mut part, surplus.saturating_sub(won));
        won += more;
        if won < surplus {
            let (more, reads) = remove_old_reads(&mut part, surplus - won);
            won += more;
            removed.extend(reads);
        }
        if won < surplus {
            // Preserve the complete suffix that already fits the low-water target.
            // Otherwise pruning can discard an accepted read to keep older calls.
            let suffix = |history: &[ApiMessage], mut size: usize| {
                let mut start = history.len();
                for (at, message) in history.iter().enumerate().rev() {
                    size += counted_message(message);
                    if size > target {
                        break;
                    }
                    if message.role == "assistant" {
                        start = at;
                    }
                }
                start
            };
            let original = &messages[first..newest];
            let (older, intact) = original.split_at(suffix(original, kept));
            if !intact.is_empty() {
                // Restrict pruning to the older prefix. No removed-read note may
                // describe a result retained in the intact suffix.
                part = older.to_vec();
                removed = remove_old_reads(&mut part, usize::MAX).1;
                clear_old_reads(&mut part, usize::MAX);
            }
            // Apply whole-exchange removal to the pruned copy. Reverting to the
            // original prefix here can lose a fitting edit behind a large read.
            let finished = suffix(&part, kept + count(intact));
            removed.extend(part.drain(..finished));
            part.extend_from_slice(intact);
        }

        let mut entries = removed_entries(&messages[..earlier]);
        entries.extend(removed_entries(&removed));
        entries.extend(removed_reads(&removed));
        let changed = earlier > 0 || !removed.is_empty() || start.is_some();
        // The start of the prompt stays when only results are cleared.
        let from = match (entries.is_empty() && earlier == 0, start) {
            (true, Some(start)) => first + start,
            _ => 0,
        };
        let question = self.rewrite_history(BudgetPrune, from..newest, |this| {
            if changed {
                this.api_messages.splice(first..newest, part);
                this.api_messages.drain(..earlier);
                this.results_left_the_prompt();
            }
            let question = question - earlier;
            add_note(&mut this.api_messages[question], entries);
            question
        });
        self.follow_known_reads();
        (question, changed)
    }

    /// Results that the model has not read yet: those after its newest answer. Shortening them costs
    /// no reuse. A read that is done again still counts as a repeat, so it cannot go on for ever.
    pub(super) fn shorten_new_results(&mut self, question: usize, chars: usize) {
        let is_reply = |message: &ApiMessage| message.role == "assistant";
        let newest = self.api_messages.iter().rposition(is_reply);
        let start = newest.unwrap_or(question).max(question) + 1;
        let new = start..self.api_messages.len();
        self.rewrite_history(BudgetPrune, new, |this| {
            this.make_results_shorter(start, chars);
        });
    }

    fn make_results_shorter(&mut self, start: usize, chars: usize) {
        let mut messages = std::mem::take(&mut self.api_messages);
        for message in messages.iter_mut().skip(start) {
            let results = match &message.content {
                Content::Blocks(_) => true,
                Content::Text(text) => is_result_text(text),
            };
            if message.role == "user" && results {
                self.shorten_results_in(message, chars);
            }
        }
        self.api_messages = messages;
    }
}

pub(super) fn counted_message(message: &ApiMessage) -> usize {
    let block = |block: &ContentBlock| match block {
        ContentBlock::Text { text, .. } => token_count(text),
        ContentBlock::ToolUse { name, input, .. } => {
            token_count(name) + token_count(&input.to_string()) + MESSAGE_FRAME
        }
        ContentBlock::ToolResult { content, .. } => token_count(content) + MESSAGE_FRAME,
        _ => 0,
    };
    MESSAGE_FRAME
        + match &message.content {
            Content::Text(text) => token_count(text),
            Content::Blocks(blocks) => blocks.iter().map(block).sum(),
        }
}

pub(super) fn is_result_text(text: &str) -> bool {
    text.starts_with("tool_result ") || text.starts_with("tool_error ")
}

/// What the model must still know: earlier requests, and calls that may have changed something.
fn removed_entries(messages: &[ApiMessage]) -> Vec<String> {
    let mut entries = Vec::new();
    let mut calls: Vec<(String, String)> = Vec::new();
    for message in messages {
        match &message.content {
            Content::Text(text) if message.role == "assistant" => {
                calls = text
                    .lines()
                    .filter_map(|line| line.strip_prefix("[tool call] "))
                    .map(|call| (String::new(), call.to_string()))
                    .collect();
            }
            Content::Text(text) if is_result_text(text) => {
                let results = text.lines().filter(|line| is_result_text(line));
                for ((_, call), result) in calls.drain(..).zip(results) {
                    let failed = result.starts_with("tool_error ").then_some(result);
                    entries.extend(call_entry(&call, failed));
                }
            }
            Content::Text(text) if is_runtime_instruction(text) => {}
            Content::Text(text) => {
                let (asked, note) = text.split_once(NOTE).unwrap_or((text, ""));
                // What an earlier pulse has read does not matter any more.
                let kept = note.lines().filter(|line| !line.ends_with(READ_REMOVED));
                entries.extend(kept.map(str::to_string));
                entries.push(format!("- asked: {}", first_line(request_in(asked))));
            }
            Content::Blocks(blocks) => {
                for block in blocks {
                    match block {
                        ContentBlock::ToolUse {
                            id, name, input, ..
                        } => {
                            let request = match name.as_str() {
                                "edit_file" | "apply_patch" => changed_line(input),
                                // The preview starts with the path.
                                "write_file" => tool_input_preview(name, input),
                                "run_command" => command_line(input),
                                _ => input.to_string(),
                            };
                            calls.push((id.clone(), format!("{name}: {request}")));
                        }
                        ContentBlock::ToolResult {
                            tool_use_id,
                            content,
                            is_error,
                            ..
                        } => {
                            if let Some(at) = calls.iter().position(|(id, _)| id == tool_use_id) {
                                let failed = is_error.then_some(content.as_str());
                                // A command that ends with a failure is a result, not an error.
                                let exit = content.lines().find(|l| l.starts_with("exit_code: "));
                                let exit = exit.filter(|line| *line != "exit_code: 0");
                                entries.extend(call_entry(&calls.remove(at).1, failed.or(exit)));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    entries
}

/// Reads of this pulse whose results are gone. Without them the model starts from the beginning
/// again, because nothing says what it has read.
fn removed_reads(messages: &[ApiMessage]) -> Vec<String> {
    let mut reads = Vec::new();
    for message in messages.iter().filter(|m| m.role == "assistant") {
        match &message.content {
            Content::Text(text) => reads.extend(
                text.lines()
                    .filter_map(|line| line.strip_prefix("[tool call] "))
                    .map(str::to_string),
            ),
            Content::Blocks(blocks) => {
                reads.extend(blocks.iter().filter_map(|block| match block {
                    ContentBlock::ToolUse { name, input, .. } => Some(format!("{name}: {input}")),
                    _ => None,
                }))
            }
        }
    }
    reads.retain(|call| is_readonly_tool(tool_name(call)));
    let entry = |call: &String| format!("- {} {READ_REMOVED}", first_line(call));
    reads.iter().map(entry).collect()
}

/// A prompt that begins with the block about the workspace names the request at its end.
fn request_in(asked: &str) -> &str {
    let names = ["\nRequest:\n", "\nTask:\n"];
    let found = names
        .iter()
        .filter_map(|name| Some(asked.rfind(name)? + name.len()));
    match asked.starts_with("## Context\n") {
        true => found.max().map_or(asked, |at| &asked[at..]),
        false => asked,
    }
}

fn tool_name(call: &str) -> &str {
    call.split([':', ' ']).next().unwrap_or(call)
}

fn call_entry(call: &str, failed: Option<&str>) -> Option<String> {
    if is_readonly_tool(tool_name(call)) {
        return None;
    }
    let outcome = failed.map_or("done".to_string(), first_line);
    Some(format!("- {} -> {outcome}", first_line(call)))
}

/// The file and the first line that is new in it. One file may have many changes, and the model
/// must see which of them are made.
fn changed_line(input: &serde_json::Value) -> String {
    let text = |name: &str| input[name].as_str().unwrap_or_default();
    let (old, new): (Vec<&str>, Vec<&str>) = match input["patch"].as_str() {
        Some(patch) => {
            let hunks = || patch.lines().skip_while(|line| !line.starts_with("@@"));
            let with = |sign: char| hunks().filter_map(move |line| line.strip_prefix(sign));
            (with('-').collect(), with('+').collect())
        }
        None => (
            text("old_str").lines().collect(),
            text("new_str").lines().collect(),
        ),
    };
    let only_in = |these: &[&str], others: &[&str]| {
        let line = these
            .iter()
            .find(|line| !line.trim().is_empty() && !others.contains(line))?;
        Some(line.trim().chars().take(CHANGE_CHARS).collect::<String>())
    };
    let path = text("path");
    match (only_in(&new, &old), only_in(&old, &new)) {
        (Some(line), _) => format!("{path}, now `{line}`"),
        (None, Some(line)) => format!("{path}, without `{line}`"),
        (None, None) => path.to_string(),
    }
}

fn command_line(input: &serde_json::Value) -> String {
    let args = input["args"].as_array().into_iter().flatten();
    let words = std::iter::once(&input["command"]).chain(args);
    let words: Vec<&str> = words.filter_map(serde_json::Value::as_str).collect();
    words.join(" ").chars().take(COMMAND_CHARS).collect()
}

fn first_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    line.chars().take(ENTRY_CHARS).collect()
}

fn add_note(question: &mut ApiMessage, mut entries: Vec<String>) {
    let Content::Text(text) = &mut question.content else {
        return;
    };
    if entries.is_empty() {
        return;
    }
    if let Some((asked, note)) = text.split_once(NOTE) {
        entries.splice(0..0, note.lines().map(str::to_string));
        *text = asked.to_string();
    }
    let mut listed = std::collections::HashSet::new();
    entries.retain(|entry| !entry.ends_with(READ_REMOVED) || listed.insert(entry.clone()));
    // Only the newest reads, and only beside everything else. They can be made again.
    let is_read = |entry: &String| entry.ends_with(READ_REMOVED);
    let reads = entries.iter().filter(|entry| is_read(entry)).count();
    let room = NOTE_ENTRIES.saturating_sub(entries.len() - reads);
    for _ in room.min(NOTE_READS)..reads {
        let oldest = entries.iter().position(is_read).expect("a read is left");
        entries.remove(oldest);
    }
    while entries.len() > NOTE_ENTRIES {
        leave_out_oldest(&mut entries);
    }
    text.push_str(NOTE);
    text.push_str(&entries.join("\n"));
}

fn leave_out_oldest(entries: &mut Vec<String>) {
    let is_request = |entry: &String| entry.starts_with("- asked:");
    let oldest = entries.iter().position(is_request).unwrap_or(1);
    if oldest < entries.len() {
        entries.remove(oldest);
    }
    entries[0] = OLDER.to_string();
}

/// The note grows with the task. It must not end the task when the window is small.
fn forget_oldest_entry(question: &mut ApiMessage) -> bool {
    let Content::Text(text) = &mut question.content else {
        return false;
    };
    let Some((asked, note)) = text.split_once(NOTE).filter(|(_, note)| *note != OLDER) else {
        return false;
    };
    let mut entries: Vec<String> = note.lines().map(str::to_string).collect();
    leave_out_oldest(&mut entries);
    *text = format!("{asked}{NOTE}{}", entries.join("\n"));
    true
}

/// Earlier requests and reads are only background. Entries about changes stay.
fn forget_earlier_requests(question: &mut ApiMessage) {
    if let Content::Text(text) = &mut question.content
        && let Some((asked, note)) = text.split_once(NOTE)
    {
        let changes: Vec<&str> = note
            .lines()
            .filter(|entry| !entry.starts_with("- asked:") && !entry.ends_with(READ_REMOVED))
            .collect();
        *text = match changes.is_empty() {
            true => asked.to_string(),
            false => format!("{asked}{NOTE}{}", changes.join("\n")),
        };
    }
}

#[cfg(test)]
#[path = "admission_contract_tests.rs"]
mod contract_tests;
#[cfg(test)]
#[path = "admission_note_tests.rs"]
mod note_tests;
#[cfg(test)]
#[path = "admission_tests.rs"]
mod tests;
