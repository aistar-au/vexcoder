use super::ConversationManager;
use super::prompt_log::RewriteCause;
use crate::api::client::{ToolKind, is_readonly_tool, tool_kind};
use crate::config::CompactionConfig;
use crate::edit_diff::DEFAULT_EDIT_DIFF_CONTEXT_LINES;
use crate::state::conversation::tools::routing::missing_read_only_location_prompt;
use crate::tool_preview::{
    ReadFileRollupSummary, ReadFileSummaryMessageStyle, ToolPreviewStyle,
    format_read_file_rollup_message, preview_tool_input, read_file_path,
};
use crate::types::{ApiMessage, Content, ContentBlock};
use anyhow::Result;
use std::time::Duration;

const LOCAL_DEFAULT_MAX_ASSISTANT_HISTORY_CHARS: usize = 1_200;
const LOCAL_DEFAULT_MAX_TOOL_RESULT_HISTORY_CHARS: usize = 2_500;
const LOCAL_DEFAULT_TOOL_TIMEOUT_SECS: u64 = 20;
const REMOTE_DEFAULT_MAX_ASSISTANT_HISTORY_CHARS: usize = 3_000;
const REMOTE_DEFAULT_MAX_TOOL_RESULT_HISTORY_CHARS: usize = 6_000;
const REMOTE_DEFAULT_TOOL_TIMEOUT_SECS: u64 = 60;
/// The text around a read, without the path, which it names three times.
const READ_FRAME_CHARS: usize = 300;

#[derive(Clone, Copy)]
pub(super) struct HistoryLimits {
    pub(super) max_assistant_history_chars: usize,
    pub(super) max_tool_result_history_chars: usize,
}

impl ConversationManager {
    pub(super) fn estimate_history_tokens(&self) -> usize {
        self.api_messages
            .iter()
            .map(|msg| match &msg.content {
                Content::Text(t) => t.len(),
                Content::Blocks(blocks) => blocks
                    .iter()
                    .map(|b| match b {
                        ContentBlock::Text { text, .. } => text.len(),
                        ContentBlock::ToolUse { input, .. } => input.to_string().len(),
                        ContentBlock::ToolResult { content, .. } => content.len(),
                        _ => 0,
                    })
                    .sum(),
            })
            .sum::<usize>()
            / 4
    }

    pub(super) fn should_compact_proactively(
        &self,
        config: &CompactionConfig,
        context_window_tokens: usize,
    ) -> bool {
        if !config.enabled || context_window_tokens == 0 {
            return false;
        }
        let threshold = context_window_tokens * (config.threshold_percent as usize) / 100;
        self.estimate_history_tokens() > threshold
    }

    pub(super) fn compact_with_summary(
        &mut self,
        keep_recent_turns: usize,
        summary_text: &str,
    ) -> usize {
        let len = self.api_messages.len();
        if len == 0 {
            return 0;
        }

        let mut user_count = 0usize;
        let mut boundary = 0;
        for i in (0..len).rev() {
            if self.api_messages[i].role == "user"
                && !message_contains_tool_result(&self.api_messages[i])
            {
                user_count += 1;
                if user_count >= keep_recent_turns {
                    boundary = i;
                    break;
                }
            }
        }

        if boundary == 0 {
            return 0;
        }

        // The summary goes into the first message that stays.
        self.rewrite_history(RewriteCause::Compaction, 0..boundary + 1, |this| {
            this.api_messages.drain(0..boundary);
            this.results_left_the_prompt();

            if !summary_text.is_empty()
                && let Some(first_message) = this.api_messages.first_mut()
                && first_message.role == "user"
                && !message_contains_tool_result(first_message)
                && let Content::Text(text) = &mut first_message.content
            {
                *text = format!(
                    "[conversation summary] {summary_text}\n\nUse the summary only as background context. Treat the current request below as authoritative and do not continue earlier file targets unless the current request asks for them.\n\n[current request]\n{text}"
                );
            }
        });
        boundary
    }

    /// Only when the user switched `compaction` on. Fitting the window is not its task.
    pub(super) fn run_proactive_compaction(
        &mut self,
        context_window_tokens: usize,
    ) -> Option<(usize, usize)> {
        let config = self.compaction_config.clone();
        if !self.should_compact_proactively(&config, context_window_tokens) {
            return None;
        }
        let messages_before = self.api_messages.len();
        let keep = config.keep_recent_turns;
        let summary = build_heuristic_summary(&self.api_messages, keep, config.summary_max_tokens);
        let removed = self.compact_with_summary(keep, &summary);
        if removed == 0 {
            return None;
        }
        let messages_after = self.api_messages.len();
        Some((messages_before, messages_after))
    }

    /// `call_is_kept`: the history has the call with all its arguments, as in a native round.
    /// A failed result then does not repeat them.
    pub(super) fn format_tool_result_for_history(
        &mut self,
        name: &str,
        input: &serde_json::Value,
        result: &Result<String>,
        call_is_kept: bool,
    ) -> String {
        let Ok(output) = result else {
            let error = result
                .as_ref()
                .err()
                .map_or_else(|| "Unknown tool error".to_string(), ToString::to_string);
            return format_tool_error_for_model_context(name, input, &error, call_is_kept);
        };

        if name == "read_file" {
            let mut path = read_file_path(input).unwrap_or_else(|| "<missing>".to_string());
            let mut content = output.as_str();
            // A note in place of lines is not counted as content of the file.
            let note = output.strip_prefix("(file ");
            if let Some(note) = note.and_then(|note| note.strip_suffix(')')) {
                return format!("Read {path}: no lines to show, the file {note}.");
            }
            // A part of a file is compared with the same part only, and is counted as a part.
            if let Some((part, lines)) = output
                .strip_prefix("(showing lines ")
                .and_then(|rest| rest.split_once('\n'))
            {
                let part = part.split([',', ')']).next().unwrap_or(part);
                path = format!("{path} lines {part}");
                content = lines;
            }
            let summary = self.read_file_history_cache.summarize(&path, content);
            return self.format_read_file_result_for_model_context(&path, output, summary);
        }

        if should_enrich_tool_result(name, output) {
            return format_generic_tool_result_for_model_context(name, input, output);
        }

        output.clone()
    }

    pub(super) fn format_read_file_result_for_model_context(
        &self,
        path: &str,
        output: &str,
        summary: ReadFileRollupSummary,
    ) -> String {
        match summary {
            ReadFileRollupSummary::Unchanged { .. } => {
                format_read_file_rollup_message(path, summary, ReadFileSummaryMessageStyle::History)
            }
            ReadFileRollupSummary::FirstRead { .. } | ReadFileRollupSummary::Changed { .. } => {
                let summary_message = match summary {
                    ReadFileRollupSummary::FirstRead { chars, lines } => format!(
                        "Read {path}: {chars} chars, {lines} lines. Snapshot included below for model context."
                    ),
                    ReadFileRollupSummary::Changed {
                        before_chars,
                        before_lines,
                        after_chars,
                        after_lines,
                    } => format!(
                        "Read {path}: content changed ({before_chars} chars/{before_lines} lines -> {after_chars} chars/{after_lines} lines). Snapshot included below for model context."
                    ),
                    ReadFileRollupSummary::Unchanged { .. } => unreachable!(),
                };
                format!(
                    "{summary_message}\nContent for model context:\n--- {path} ---\n{output}\n--- end {path} ---"
                )
            }
        }
    }
}

pub(super) fn message_contains_tool_result(message: &ApiMessage) -> bool {
    match &message.content {
        Content::Blocks(blocks) => blocks
            .iter()
            .any(|block| matches!(block, ContentBlock::ToolResult { .. })),
        Content::Text(text) => text_protocol_tool_result_message(text),
    }
}

fn text_protocol_tool_result_message(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("tool_result ") || trimmed.starts_with("tool_error ")
    })
}

pub(super) fn resolve_history_limits(is_local_endpoint: bool) -> HistoryLimits {
    let defaults = if is_local_endpoint {
        HistoryLimits {
            max_assistant_history_chars: LOCAL_DEFAULT_MAX_ASSISTANT_HISTORY_CHARS,
            max_tool_result_history_chars: LOCAL_DEFAULT_MAX_TOOL_RESULT_HISTORY_CHARS,
        }
    } else {
        HistoryLimits {
            max_assistant_history_chars: REMOTE_DEFAULT_MAX_ASSISTANT_HISTORY_CHARS,
            max_tool_result_history_chars: REMOTE_DEFAULT_MAX_TOOL_RESULT_HISTORY_CHARS,
        }
    };

    HistoryLimits {
        max_assistant_history_chars: env_override_usize(
            "VEX_MAX_ASSISTANT_HISTORY_CHARS",
            defaults.max_assistant_history_chars,
            200,
            20_000,
        ),
        max_tool_result_history_chars: env_override_usize(
            "VEX_MAX_TOOL_RESULT_HISTORY_CHARS",
            defaults.max_tool_result_history_chars,
            200,
            40_000,
        ),
    }
}

/// How many characters of a file one read may return, so that the history takes the read whole.
/// The rest is for what `format_read_file_result_for_model_context` puts around it.
pub(super) fn max_read_chars(is_local_endpoint: bool, input: &serde_json::Value) -> usize {
    let path = read_file_path(input).map_or(0, |path| path.chars().count());
    let limits = resolve_history_limits(is_local_endpoint);
    let frame = READ_FRAME_CHARS + 3 * path;
    limits.max_tool_result_history_chars.saturating_sub(frame)
}

pub(super) fn resolve_tool_timeout(is_local_endpoint: bool) -> Duration {
    let default_secs = if is_local_endpoint {
        LOCAL_DEFAULT_TOOL_TIMEOUT_SECS
    } else {
        REMOTE_DEFAULT_TOOL_TIMEOUT_SECS
    };

    let secs = std::env::var("VEX_TOOL_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default_secs)
        .clamp(2, 300);
    Duration::from_secs(secs)
}

/// The same for every endpoint (ADR-023). A pulse without progress ends much earlier.
pub(super) fn resolve_max_tool_rounds() -> usize {
    env_override_usize("VEX_MAX_TOOL_ROUNDS", 24, 2, 64)
}

pub(super) fn env_override_usize(key: &str, default: usize, min: usize, max: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .map(|v| v.clamp(min, max))
        .unwrap_or(default)
}

const ENRICHED_TOOL_RESULT_INLINE_CHARS: usize = 240;

const CUT_START: &str = "\n...[";
const CUT_END: &str = " chars omitted]...\n";

/// What earlier cuts took away, when their marks are in `text`. The marks are no part of the text.
fn lost_before(text: &str) -> usize {
    let marks = text.match_indices(CUT_END).filter_map(|(end, _)| {
        let number = &text[text[..end].rfind(CUT_START)? + CUT_START.len()..end];
        let mark = CUT_START.len() + number.len() + CUT_END.len();
        number.parse::<usize>().ok()?.checked_sub(mark)
    });
    marks.fold(0, usize::saturating_add)
}

/// Takes the middle out. The mark in its place tells the whole loss, also of a text that was cut
/// before.
pub(super) fn truncate_for_history(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    if total <= max_chars {
        return text.to_string();
    }

    let mut omitted = total - max_chars;
    loop {
        let mark = format!("{CUT_START}{omitted}{CUT_END}");
        if mark.len() >= max_chars {
            return chars.into_iter().take(max_chars).collect();
        }
        let kept = max_chars - mark.len();
        let (head, rest) = chars.split_at(kept / 2);
        let (middle, suffix) = rest.split_at(total - kept);
        let middle: String = middle.iter().collect();
        let lost = (total - kept).saturating_add(lost_before(&middle));
        // A longer number leaves less room for the text.
        if lost <= omitted {
            let (head, suffix): (String, String) = (head.iter().collect(), suffix.iter().collect());
            return format!("{head}{mark}{suffix}");
        }
        omitted = lost;
    }
}

fn should_enrich_tool_result(name: &str, output: &str) -> bool {
    if output.chars().count() > ENRICHED_TOOL_RESULT_INLINE_CHARS || output.contains('\n') {
        return true;
    }

    is_readonly_tool(name) && tool_kind(name) != Some(ToolKind::Read)
}

fn format_generic_tool_result_for_model_context(
    name: &str,
    input: &serde_json::Value,
    output: &str,
) -> String {
    let request = preview_tool_input(
        name,
        input,
        ToolPreviewStyle::Structured,
        DEFAULT_EDIT_DIFF_CONTEXT_LINES,
    );
    let (chars, lines) = crate::state::conversation::tools::text_stats(output);

    let mut rendered = format!("Tool {name} completed.");
    if !request.trim().is_empty() {
        rendered.push_str("\nRequest:\n");
        rendered.push_str(&indent_block(&request, "  "));
    }
    rendered.push_str(&format!("\nResult: {chars} chars, {lines} lines."));
    if name == "git_status" && input["short"] != false && output != "No changes." {
        rendered.push_str(
            " \"M \" is staged, \" M\" is changed but not staged, \"??\" is new and not staged.",
        );
    }

    if !output.trim().is_empty() {
        rendered.push_str("\nOutput:\n");
        rendered.push_str(output);
    }

    rendered
}

fn format_tool_error_for_model_context(
    name: &str,
    input: &serde_json::Value,
    error: &str,
    call_is_kept: bool,
) -> String {
    let error = preferred_tool_error_message(name, input, error);
    let request = if call_is_kept {
        String::new()
    } else {
        preview_tool_input(
            name,
            input,
            ToolPreviewStyle::Structured,
            DEFAULT_EDIT_DIFF_CONTEXT_LINES,
        )
    };
    let mut rendered = format!("Tool {name} failed.");
    if !request.trim().is_empty() {
        rendered.push_str("\nRequest:\n");
        rendered.push_str(&indent_block(&request, "  "));
    }
    rendered.push_str("\nError:\n");
    rendered.push_str(&indent_block(&error, "  "));

    if let Some(hint) = tool_error_hint(name) {
        rendered.push_str("\nSuggested next step:\n  ");
        rendered.push_str(hint);
    }

    rendered
}

fn preferred_tool_error_message(name: &str, input: &serde_json::Value, error: &str) -> String {
    if let Some(prompt) = missing_read_only_location_prompt(name, input) {
        return prompt;
    }

    error.to_string()
}

fn tool_error_hint(name: &str) -> Option<&'static str> {
    use ToolKind::*;
    match tool_kind(name)? {
        Read | List | Find => Some(
            "Locate the workspace-relative target first, then retry with an explicit path or pattern.",
        ),
        Search => Some(
            "Retry with a focused query or a concrete path scope so the next search result is easier to use.",
        ),
        Write | Patch => Some(
            "Re-read the target path and retry with a streamlined file edit or patch that preserves local style; for Rust, keep the diff rustfmt-consistent.",
        ),
        GitRead => {
            Some("Retry with a focused git target if the repository state is larger than expected.")
        }
        GitWrite | Command => None,
    }
}

fn indent_block(text: &str, indent: &str) -> String {
    text.lines()
        .map(|line| format!("{indent}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_heuristic_summary(
    messages: &[ApiMessage],
    keep_recent_turns: usize,
    max_tokens: usize,
) -> String {
    let len = messages.len();
    if len == 0 {
        return String::new();
    }

    let mut user_count = 0usize;
    let mut boundary = 0;
    for i in (0..len).rev() {
        if messages[i].role == "user" && !message_contains_tool_result(&messages[i]) {
            user_count += 1;
            if user_count >= keep_recent_turns {
                boundary = i;
                break;
            }
        }
    }
    if boundary == 0 {
        return String::new();
    }

    let max_bytes = max_tokens * 4;
    let mut parts: Vec<String> = Vec::new();
    let mut total_bytes = 0usize;

    for msg in &messages[..boundary] {
        if msg.role != "user" || message_contains_tool_result(msg) {
            continue;
        }

        let role = &msg.role;
        let first_line = match &msg.content {
            Content::Text(t) => summary_user_text_line(t).unwrap_or_default(),
            Content::Blocks(blocks) => blocks
                .iter()
                .find_map(|b| match b {
                    ContentBlock::Text { text, .. } => text.lines().next().map(String::from),
                    ContentBlock::ToolUse { name, .. } => Some(format!("[tool: {name}]")),
                    ContentBlock::ToolResult { content, .. } => {
                        content.lines().next().map(String::from)
                    }
                    _ => None,
                })
                .unwrap_or_default(),
        };
        if first_line.is_empty() {
            continue;
        }
        let entry = format!("- {role}: {first_line}");
        total_bytes += entry.len();
        if total_bytes > max_bytes {
            break;
        }
        parts.push(entry);
    }

    if parts.is_empty() {
        return String::new();
    }

    parts.join("\n")
}

fn summary_user_text_line(text: &str) -> Option<String> {
    if let Some((_, current_request)) = text.split_once("[current request]\n") {
        return current_request
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_string);
    }

    text.lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty()
                && !line.starts_with("[conversation summary]")
                && !line.starts_with("Use the summary only as background context.")
                && !line.starts_with("Treat the current request below as authoritative")
        })
        .map(str::to_string)
}
