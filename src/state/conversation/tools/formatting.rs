use crate::edit_diff::DEFAULT_EDIT_DIFF_CONTEXT_LINES;
use crate::git::GitTool;
use crate::tool_preview::{ToolPreviewStyle, preview_tool_input};
use crate::types::ContentBlock;
use crate::util::parse_bool_flag;

pub(crate) fn text_stats(text: &str) -> (usize, usize) {
    (
        text.chars().count(),
        text.lines().count().max(usize::from(!text.is_empty())),
    )
}

pub(crate) fn default_tool_approval_enabled(is_local_endpoint: bool) -> bool {
    !is_local_endpoint
}

pub(crate) fn tool_approval_enabled(is_local_endpoint: bool) -> bool {
    std::env::var("VEX_TOOL_CONFIRM")
        .ok()
        .and_then(parse_bool_flag)
        .unwrap_or(default_tool_approval_enabled(is_local_endpoint))
}

pub(crate) fn tool_input_preview(tool_name: &str, input: &serde_json::Value) -> String {
    preview_tool_input(
        tool_name,
        input,
        ToolPreviewStyle::Compact,
        DEFAULT_EDIT_DIFF_CONTEXT_LINES,
    )
}

pub(crate) fn render_loop_limit_guard_message(
    last_assistant_text: &str,
    max_rounds: usize,
) -> String {
    render_loop_guard_message(
        last_assistant_text,
        format!("Stopped after {max_rounds} tool rounds to prevent an infinite loop."),
    )
}

pub(crate) fn render_repeated_tool_guard_message(last_assistant_text: &str) -> String {
    render_loop_guard_message(
        last_assistant_text,
        "Repeated identical read/search tool calls detected; stopped to prevent an infinite loop."
            .to_string(),
    )
}

pub(crate) fn render_repeated_mutating_tool_guard_message(last_assistant_text: &str) -> String {
    render_loop_guard_message(
        last_assistant_text,
        "Repeated identical mutating tool calls detected; stopped to prevent an infinite loop. Verify edit_file arguments include path, old_str, and new_str.".to_string(),
    )
}

pub(crate) fn render_tool_denied_message(tool_name: &str) -> String {
    if tool_requires_confirmation(tool_name) {
        format!("Stopped: approval denied for {tool_name}. No file changes were made.")
    } else {
        format!("Stopped: approval denied for {tool_name}. No tool actions were performed.")
    }
}

pub(crate) fn render_missing_tool_evidence_guard_message(last_assistant_text: &str) -> String {
    render_loop_guard_message(
        last_assistant_text,
        "Model did not call any tool call required to answer this request with workspace evidence."
            .to_string(),
    )
}

pub(crate) fn render_loop_guard_message(last_assistant_text: &str, reason: String) -> String {
    let summary = if last_assistant_text.trim().is_empty() {
        "No final assistant answer was produced.".to_string()
    } else {
        last_assistant_text.to_string()
    };
    format!("{summary}\n\n[loop guard] {reason}")
}

pub(crate) use crate::api::client::is_readonly_tool as is_read_only_tool_name;

pub(crate) fn is_read_only_tool_round(blocks: &[ContentBlock]) -> bool {
    blocks.iter().all(|block| {
        matches!(
            block,
            ContentBlock::ToolUse { name, .. } if is_read_only_tool_name(name)
        )
    })
}

pub(crate) fn tool_can_run_in_parallel(name: &str) -> bool {
    is_read_only_tool_name(name)
}

pub(crate) fn is_parallel_safe_tool_round(blocks: &[ContentBlock]) -> bool {
    !blocks.is_empty()
        && blocks.iter().all(|block| {
            matches!(
                block,
                ContentBlock::ToolUse { name, .. } if tool_can_run_in_parallel(name)
            )
        })
}

pub(crate) fn should_parallelize_tool_round(
    blocks: &[ContentBlock],
    require_tool_approval: bool,
) -> bool {
    !require_tool_approval && blocks.len() > 1 && is_parallel_safe_tool_round(blocks)
}

pub(crate) fn is_mutating_tool_round(blocks: &[ContentBlock]) -> bool {
    blocks.iter().any(|block| {
        matches!(
            block,
            ContentBlock::ToolUse { name, .. } if tool_requires_confirmation(name)
        )
    })
}

pub(crate) fn tool_requires_confirmation(name: &str) -> bool {
    if name.starts_with("mcp.") {
        return true;
    }
    if GitTool::changes_repository(name) {
        return true;
    }
    matches!(
        name,
        "write_file"
            | "apply_patch"
            | "edit_file"
            | "rename_file"
            | "run_command"
            | "run_shell_command"
            | "bash"
            | "call_command"
            | "call_bash"
    )
}

pub(crate) fn tool_round_signature(blocks: &[ContentBlock]) -> Vec<String> {
    let mut signature = Vec::new();
    for block in blocks {
        if let ContentBlock::ToolUse { name, input, .. } = block {
            let payload = serde_json::to_string(input).unwrap_or_else(|_| input.to_string());
            signature.push(format!("{name}:{payload}"));
        }
    }
    signature
}

pub(crate) fn builtin_supported_git_tools_response(
    input: &str,
    offered: &[String],
) -> Option<String> {
    let normalized = input.to_ascii_lowercase();
    let asks_git_capabilities = (normalized.contains("git tool")
        || normalized.contains("git tools")
        || normalized.contains("git command")
        || normalized.contains("git commands"))
        && (normalized.contains("what")
            || normalized.contains("which")
            || normalized.contains("can you")
            || normalized.contains("available"));
    if !asks_git_capabilities {
        return None;
    }

    let git: Vec<&str> = offered
        .iter()
        .map(String::as_str)
        .filter(|name| GitTool::from_name(name).is_some())
        .collect();
    Some(if git.is_empty() {
        "No built-in git tools are available in this session.".to_string()
    } else {
        format!("Built-in git tools available here: {}.", git.join(", "))
    })
}
