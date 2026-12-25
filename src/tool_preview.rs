use crate::edit_diff::format_edit_hunks;
use serde_json::Value;

const PARTIAL_TOOL_INPUT_PREVIEW_CHAR_LIMIT: usize = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolPreviewStyle {
    Compact,
    Structured,
}

pub fn content_stats(content: &str) -> (usize, usize) {
    (
        content.chars().count(),
        content
            .lines()
            .count()
            .max(usize::from(!content.is_empty())),
    )
}

pub fn preview_lines(
    marker: Option<char>,
    text: &str,
    max_lines: usize,
    start_line: usize,
    indent: &str,
) -> String {
    if text.is_empty() {
        return match marker {
            Some(marker) => format!("{indent}{start_line} {marker} <empty>\n"),
            None => format!("{indent}{start_line}   <empty>\n"),
        };
    }

    let mut out = String::new();
    let lines: Vec<&str> = text.lines().collect();
    for (idx, line) in lines.iter().take(max_lines).enumerate() {
        let line_number = start_line + idx;
        match marker {
            Some(marker) => out.push_str(&format!("{indent}{line_number} {marker} {line}\n")),
            None => out.push_str(&format!("{indent}{line_number}   {line}\n")),
        }
    }
    if lines.len() > max_lines {
        out.push_str(&format!(
            "{indent}... ({} more lines)\n",
            lines.len() - max_lines
        ));
    }
    out
}

pub fn preview_edit_file_input(
    input: &serde_json::Value,
    summary_indent: &str,
    diff_indent: &str,
    diff_context_lines: usize,
) -> String {
    let path =
        first_input_str(input, &["path", "file_path", "file", "filename"]).unwrap_or("<missing>");
    let old_str = first_input_str(
        input,
        &["old_str", "old_text", "old_string", "find", "search"],
    )
    .unwrap_or("");
    let new_str = first_input_str(
        input,
        &[
            "new_str",
            "new_text",
            "new_string",
            "replace",
            "replace_with",
            "replacement",
        ],
    )
    .unwrap_or("");

    let (old_chars, old_lines) = content_stats(old_str);
    let (new_chars, new_lines) = content_stats(new_str);

    let mut out = String::new();
    out.push_str(&format!("path: {path}\n"));
    out.push_str(&format!(
        "{summary_indent}change: {old_chars} chars/{old_lines} lines -> {new_chars} chars/{new_lines} lines\n"
    ));
    out.push_str(&format_edit_hunks(
        old_str,
        new_str,
        diff_indent,
        diff_context_lines,
    ));
    out
}

pub fn preview_write_file_input(
    input: &serde_json::Value,
    line_indent: &str,
    marker: Option<char>,
    max_lines: usize,
) -> String {
    let path = first_input_str(input, &["path", "file_path", "file"]).unwrap_or("<missing>");
    let content = first_input_str(input, &["content", "text"]).unwrap_or("");
    let (chars, lines) = content_stats(content);

    let mut out = String::new();
    out.push_str(&format!("path: {path}\n"));
    out.push_str(&format!("content: {chars} chars, {lines} lines\n"));
    out.push_str(&preview_lines(marker, content, max_lines, 1, line_indent));
    out
}

fn first_input_str<'a>(input: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| input.get(*key).and_then(|value| value.as_str()))
}

fn first_input_u64(input: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| input.get(*key).and_then(|value| value.as_u64()))
}

pub fn preview_tool_input(
    tool_name: &str,
    input: &Value,
    style: ToolPreviewStyle,
    diff_context_lines: usize,
) -> String {
    if input.as_object().is_some_and(|obj| obj.is_empty()) {
        return "...".to_string();
    }
    match (style, tool_name) {
        (ToolPreviewStyle::Compact, "edit_file") => {
            preview_edit_file_input(input, "", "  ", diff_context_lines)
        }
        (ToolPreviewStyle::Structured, "edit_file") => {
            preview_edit_file_input(input, "", "    ", diff_context_lines)
        }
        (ToolPreviewStyle::Compact, "write_file") => {
            preview_write_file_input(input, "  ", Some('+'), usize::MAX)
        }
        (ToolPreviewStyle::Structured, "write_file") => {
            preview_write_file_input(input, "    ", Some('+'), usize::MAX)
        }
        (ToolPreviewStyle::Structured, "read_file") => {
            let path =
                first_input_str(input, &["path", "file_path", "file"]).unwrap_or("<missing>");
            let mut out = format!("path: {path}");
            if let Some(offset) = input.get("offset").and_then(|v| v.as_u64()) {
                out.push_str(&format!("\noffset: {offset}"));
            }
            if let Some(limit) = input.get("limit").and_then(|v| v.as_u64()) {
                out.push_str(&format!("\nlimit: {limit}"));
            }
            if let Some(cursor) = input.get("cursor").and_then(Value::as_str) {
                out.push_str(&format!("\ncursor: {cursor}"));
            }
            out
        }
        (ToolPreviewStyle::Structured, "rename_file") => {
            let old_path =
                first_input_str(input, &["old_path", "from", "source_path"]).unwrap_or("<missing>");
            let new_path =
                first_input_str(input, &["new_path", "to", "target_path"]).unwrap_or("<missing>");
            format!("old_path: {old_path}\nnew_path: {new_path}")
        }
        (ToolPreviewStyle::Structured, "list_files" | "list_directory" | "list_dir") => {
            let path = first_input_str(input, &["path", "dir", "directory", "root"]).unwrap_or(".");
            let max_entries =
                first_input_u64(input, &["max_entries", "max_results", "limit"]).unwrap_or(100);
            format!("path: {path}\nmax_entries: {max_entries}")
        }
        (ToolPreviewStyle::Structured, "glob_files") => {
            let pattern =
                first_input_str(input, &["pattern", "glob", "query"]).unwrap_or("<missing>");
            let max_results =
                first_input_u64(input, &["max_results", "limit", "max_entries"]).unwrap_or(50);
            format!("pattern: {pattern}\nmax_results: {max_results}")
        }
        (ToolPreviewStyle::Structured, "search_files" | "search") => {
            let query = first_input_str(input, &["query", "pattern", "text", "search", "needle"])
                .unwrap_or("<missing>");
            let max_results =
                first_input_u64(input, &["max_results", "limit", "max_entries"]).unwrap_or(30);

            let mut out = String::new();
            out.push_str(&format!("query: {query}\n"));
            if let Some(path) = first_input_str(input, &["path", "dir", "directory", "root"]) {
                out.push_str(&format!("path: {path}\n"));
            }
            out.push_str(&format!("max_results: {max_results}"));
            out
        }
        (ToolPreviewStyle::Structured, _) => {
            if input.as_object().map(|obj| obj.is_empty()).unwrap_or(false) {
                "(no arguments)".to_string()
            } else {
                serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string())
            }
        }
        (ToolPreviewStyle::Compact, _) => {
            serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string())
        }
    }
}

pub fn preview_partial_tool_input(tool_name: &str, raw_input: &str) -> String {
    let compact = raw_input.trim();
    if compact.is_empty() {
        return format!("{tool_name}: waiting for streamed input");
    }

    let char_count = compact.chars().count();
    let preview = compact
        .chars()
        .take(PARTIAL_TOOL_INPUT_PREVIEW_CHAR_LIMIT)
        .collect::<String>();
    let suffix = if char_count > PARTIAL_TOOL_INPUT_PREVIEW_CHAR_LIMIT {
        "..."
    } else {
        ""
    };

    format!("{tool_name}: partial streamed input\n{preview}{suffix}\n(awaiting valid JSON)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_preview_lines_with_and_without_marker() {
        assert_eq!(preview_lines(Some('+'), "", 10, 1, "  "), "  1 + <empty>\n");
        assert_eq!(
            preview_lines(None, "a\nb", 10, 1, "  "),
            "  1   a\n  2   b\n"
        );
    }

    #[test]
    fn test_preview_partial_tool_input_shows_streaming_state() {
        let preview = preview_partial_tool_input("read_file", r#"{"path":"src/"#);
        assert!(preview.contains("read_file: partial streamed input"));
        assert!(preview.contains(r#"{"path":"src/"#));
        assert!(preview.contains("awaiting valid JSON"));
    }

    #[test]
    fn test_preview_edit_file_input_supports_alias_keys() {
        let input = serde_json::json!({
            "file_path": "src/calculator.rs",
            "old_text": "fn old() {}\n",
            "new_text": "fn new() {}\n",
        });
        let preview = preview_edit_file_input(&input, "", "  ", 2);
        assert!(preview.contains("path: src/calculator.rs"));
        assert!(preview.contains("change: "));
        assert!(preview.contains("->"));
    }

    #[test]
    fn test_preview_write_file_input_supports_alias_keys() {
        let input = serde_json::json!({
            "file_path": "src/calculator.rs",
            "text": "fn main() {}\n",
        });
        let preview = preview_write_file_input(&input, "  ", Some('+'), 10);
        assert!(preview.contains("path: src/calculator.rs"));
        assert!(preview.contains("content: "));
        assert!(preview.contains("lines"));
    }

    #[test]
    fn test_preview_search_and_read_inputs_support_alias_keys() {
        let search = serde_json::json!({
            "text": "release",
            "directory": "docs",
            "limit": 7,
        });
        let preview = preview_tool_input("search_files", &search, ToolPreviewStyle::Structured, 3);
        assert!(preview.contains("query: release"));
        assert!(preview.contains("path: docs"));
        assert!(preview.contains("max_results: 7"));

        let read = serde_json::json!({
            "file": "RELEASING.md",
            "offset": 50,
            "limit": 25,
        });
        let preview = preview_tool_input("read_file", &read, ToolPreviewStyle::Structured, 3);
        assert!(preview.contains("path: RELEASING.md"));
        assert!(preview.contains("offset: 50"));
        assert!(preview.contains("limit: 25"));
    }
}
