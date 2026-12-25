use super::config::{
    read_file_max_lines, write_file_diff_preferred_above_lines, write_file_max_lines,
};
use super::index::{CODEBASE_INDEX, build_codebase_index};
use super::*;
use crate::config::SearchConfig;
use crate::tools::pulse_ledger::file_fingerprint;
use crate::tools::search;
use crate::tools::{ToolOperator, glob_files, list_dir};
use anyhow::{Result, bail};
#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::sync::Arc;
use std::sync::Mutex;

#[cfg(test)]
pub(crate) fn call_tool_blocking_with_operator(
    tool_operator: &ToolOperator,
    name: &str,
    input: &serde_json::Value,
    search_config: &SearchConfig,
    max_read_chars: usize,
    mock_tool_operator_responses: Option<Arc<Mutex<HashMap<String, String>>>>,
) -> Result<String> {
    if let Some(responses_arc) = mock_tool_operator_responses {
        let responses = responses_arc.lock().unwrap();
        if name == "read_file" {
            let path = required_tool_string(input, name, "path")?;
            if let Some(content) = responses.get(path) {
                return Ok(content.clone());
            }
            return Err(anyhow::anyhow!(
                "Mock tool 'read_file' not configured for path: {}",
                path
            ));
        }
    }

    call_tool_routing_with_config(tool_operator, name, input, search_config, max_read_chars)
}

#[cfg(not(test))]
pub(crate) fn call_tool_blocking_with_operator(
    tool_operator: &ToolOperator,
    name: &str,
    input: &serde_json::Value,
    search_config: &SearchConfig,
    max_read_chars: usize,
) -> Result<String> {
    call_tool_routing_with_config(tool_operator, name, input, search_config, max_read_chars)
}

#[cfg(test)]
pub(crate) fn call_tool_routing(
    tool_operator: &ToolOperator,
    name: &str,
    input: &serde_json::Value,
) -> Result<String> {
    call_tool_routing_with_config(
        tool_operator,
        name,
        input,
        &SearchConfig::default(),
        usize::MAX,
    )
}

/// `max_read_chars`: what the history takes of one read. A longer part would lose its middle.
pub(crate) fn call_tool_routing_with_config(
    tool_operator: &ToolOperator,
    name: &str,
    input: &serde_json::Value,
    search_config: &SearchConfig,
    max_read_chars: usize,
) -> Result<String> {
    let get_bool =
        |key: &str, default: bool| input.get(key).and_then(|v| v.as_bool()).unwrap_or(default);
    // A JSON Schema integer may be written with a zero fractional part.
    let number = |key: &str| {
        input
            .get(key)?
            .as_f64()
            .filter(|n| n.fract() == 0.0 && (1.0..=2147483647.0).contains(n))
            .map(|n| n as usize)
    };
    let get_usize = |key: &str, default: usize| number(key).unwrap_or(default);

    match name {
        "read_file" => {
            let path = required_tool_string(input, name, "path")?;
            let offset = number("offset");
            let limit = number("limit");

            let limit = limit.or(Some(read_file_max_lines()));
            let part = tool_operator.read_file_range(path, offset, limit, max_read_chars)?;
            if let Some((first, last)) = part.lines
                && let Ok(Some(resolved)) = tool_operator.existing_path(path)
                && !resolved.is_dir()
                && let Ok(fingerprint) = file_fingerprint(&resolved)
            {
                let mut reads = tool_operator.reads();
                reads.record(resolved, first, last, fingerprint);
            }
            Ok(part.text)
        }
        "write_file" => {
            let path = required_tool_string(input, name, "path")?;
            let content = required_text(input, name, "content")?;
            let (chars, lines) = text_stats(content);

            let max_lines = write_file_max_lines();
            if lines > max_lines {
                bail!(
                    "write_file rejected: {lines} lines exceeds the {max_lines}-line limit. \
                     Use apply_patch or edit_file for large files."
                );
            }

            tool_operator.write_file(path, content)?;
            let result = format!("Wrote {path} ({chars} chars, {lines} lines).");

            let diff_threshold = write_file_diff_preferred_above_lines();
            let warning = if lines > diff_threshold {
                format!(
                    "\nWarning: file has {lines} lines (>{diff_threshold}). \
                     Prefer apply_patch or edit_file for large-file edits."
                )
            } else {
                String::new()
            };

            refresh_codebase_index(path, tool_operator.working_dir(), search_config);
            Ok(format!("{result}{warning}"))
        }
        "apply_patch" => {
            let path = required_tool_string(input, name, "path")?;
            let patch = non_empty_text(input, name, "patch")?;
            let pending = tool_operator.propose_patch(path, patch)?;
            let done = format!("Applied patch to {path} {}.", pending.done);
            tool_operator.apply_patch(pending)?;
            refresh_codebase_index(path, tool_operator.working_dir(), search_config);
            Ok(done)
        }
        "edit_file" => {
            let path = required_tool_string(input, name, "path")?;
            let old_str = non_empty_text(input, name, "old_str")?;
            let new_str = required_text(input, name, "new_str")?;
            let (old_chars, old_lines) = text_stats(old_str);
            let (new_chars, new_lines) = text_stats(new_str);
            let line = tool_operator.edit_file(path, old_str, new_str)?;
            refresh_codebase_index(path, tool_operator.working_dir(), search_config);
            let done = match (old_lines, new_lines) {
                (1.., 0) => "Deleted",
                (0, 1..) => "Inserted",
                _ => "Updated",
            };
            Ok(format!(
                "{done} snippet in {path} at line {line} ({old_chars} chars/{old_lines} lines -> {new_chars} chars/{new_lines} lines)."
            ))
        }
        "rename_file" => {
            let old_path = required_tool_string(input, name, "old_path")?;
            let new_path = required_tool_string(input, name, "new_path")?;
            let result = tool_operator.rename_file(old_path, new_path)?;
            refresh_codebase_index(old_path, tool_operator.working_dir(), search_config);
            refresh_codebase_index(new_path, tool_operator.working_dir(), search_config);
            Ok(result)
        }
        "list_files" | "list_directory" => {
            tool_operator.list_files(input["path"].as_str(), get_usize("max_entries", 100))
        }
        "list_dir" => list_dir(
            tool_operator,
            input["path"].as_str(),
            get_usize("max_entries", 200),
        ),
        "glob_files" => {
            let pattern = required_tool_string(input, name, "pattern")?;
            glob_files(tool_operator, pattern, get_usize("max_results", 50))
        }
        "search_files" | "search" => {
            let query = required_tool_string(input, name, "query")?;
            tool_operator.search_files(query, input["path"].as_str(), get_usize("max_results", 30))
        }
        "git_output" => bail!("git_output needs a conversation with a saved Git result"),
        "git_status" => tool_operator.git_status(
            get_bool("short", true),
            input.get("path").and_then(|v| v.as_str()),
        ),
        "git_diff" => tool_operator.git_diff(
            get_bool("cached", false),
            input.get("path").and_then(|v| v.as_str()),
        ),
        "git_log" => {
            let count = match input.get("max_count") {
                None => 10,
                Some(value) => {
                    let Some(n) = value
                        .as_f64()
                        .filter(|n| n.fract() == 0.0 && (1.0..=100.0).contains(n))
                    else {
                        bail!("git_log requires an integer max_count from 1 through 100");
                    };
                    n as usize
                }
            };
            tool_operator.git_log(count)
        }
        "git_show" => tool_operator.git_show(required_tool_string(input, name, "revision")?),
        "git_add" => tool_operator.git_add(non_empty_text(input, name, "path")?),
        "git_commit" => tool_operator.git_commit(required_tool_string(input, name, "message")?),
        "search_content" => {
            let query = required_tool_string(input, name, "query")?;
            let path_glob = input.get("path_glob").and_then(|v| v.as_str());
            let matches = tool_operator.search_content(query, path_glob)?;
            if matches.is_empty() {
                return tool_operator.no_content(query, path_glob);
            }
            Ok(matches
                .iter()
                .map(|m| {
                    format!(
                        "{}:{}: {}",
                        tool_operator.to_workspace_relative_display(&m.file),
                        m.line_number,
                        m.line_text
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "find_files" => {
            let name_glob = required_tool_string(input, name, "name_glob")?;
            let files = tool_operator.find_files(name_glob)?;
            if files.is_empty() {
                return Ok("(no files found)".to_string());
            }
            Ok(files
                .iter()
                .map(|p| tool_operator.to_workspace_relative_display(p))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "codebase_search" => {
            if !search_config.enabled {
                bail!("codebase_search is disabled by [search].enabled=false");
            }
            let query = required_tool_string(input, name, "query")?;
            let max_results = number("max_results");
            let idx_mutex = CODEBASE_INDEX.get_or_init(|| {
                let chunks = build_codebase_index(tool_operator.working_dir(), search_config);
                Mutex::new(chunks)
            });
            let idx = idx_mutex
                .lock()
                .map_err(|_| anyhow::anyhow!("codebase index lock poisoned"))?;
            let results = search::codebase_search(query, &idx, max_results);
            Ok(search::format_search_results(query, &results))
        }

        "run_command" => bail!("run_command must call through the async runtime command runner"),
        _ => bail!("Unknown tool: {name}"),
    }
}

pub(crate) fn required_tool_string<'a>(
    input: &'a serde_json::Value,
    tool: &str,
    key: &str,
) -> Result<&'a str> {
    let value = input[key].as_str().map(str::trim).unwrap_or("");
    if value.is_empty() {
        bail!("{tool} requires a non-empty '{key}' string argument");
    }
    Ok(value)
}

/// Text that a changing tool needs. An empty text is allowed when it was sent.
fn required_text<'a>(input: &'a serde_json::Value, tool: &str, field: &str) -> Result<&'a str> {
    match input.get(field) {
        Some(serde_json::Value::String(text)) => Ok(text),
        Some(_) => bail!("{tool} needs \"{field}\" as text. Nothing was changed."),
        None => bail!("{tool} needs \"{field}\". Nothing was changed."),
    }
}

fn non_empty_text<'a>(input: &'a serde_json::Value, tool: &str, field: &str) -> Result<&'a str> {
    match required_text(input, tool, field)? {
        "" => bail!("{tool} requires a non-empty '{field}' string argument"),
        text => Ok(text),
    }
}

/// A value of another type is there. It is wrong, not missing.
fn is_missing(value: &serde_json::Value) -> bool {
    value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty())
}

pub(crate) fn missing_mutating_location_prompt(
    name: &str,
    input: &serde_json::Value,
) -> Option<String> {
    let missing = |key: &str| is_missing(&input[key]);

    match name {
        "write_file" => {
            if missing("path") {
                Some("I need the target file path before creating a file. Please provide an explicit path like `src/calculator.rs`. No file changes were made.".to_string())
            } else {
                None
            }
        }
        "apply_patch" => {
            if missing("path") {
                Some("I need the target file path before applying a patch. Please provide an explicit path like `src/calculator.rs`. No file changes were made.".to_string())
            } else {
                None
            }
        }
        "edit_file" => {
            if missing("path") {
                Some("I need the target file path before editing a file. Please provide an explicit path like `src/calculator.rs`. No file changes were made.".to_string())
            } else {
                None
            }
        }
        "rename_file" => {
            if missing("old_path") || missing("new_path") {
                Some("I need both source and destination file paths before renaming. Please provide `old_path` and `new_path`. No file changes were made.".to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(crate) fn missing_read_only_location_prompt(
    name: &str,
    input: &serde_json::Value,
) -> Option<String> {
    let missing = |key: &str| is_missing(&input[key]);

    match name {
        "read_file" => {
            if missing("path") {
                Some("I need an explicit file path before reading a file. If the user referenced a file with `@` or a `[file: ...]` block, extract that exact path and reuse the embedded content when it is sufficient; otherwise call `read_file` or `search_files` with that concrete path for targeted inspection. Do not invent a substitute filename or retry without a non-empty `path`. No file changes were made.".to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod required_text_tests {
    use super::*;
    use serde_json::json;

    fn call(tool: &str, input: serde_json::Value) -> (bool, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        std::fs::write(&file, "keep me and this").unwrap();
        let operator = ToolOperator::new(dir.path().to_path_buf());
        let result = call_tool_blocking_with_operator(
            &operator,
            tool,
            &input,
            &SearchConfig::default(),
            usize::MAX,
            None,
        );
        let text = match &result {
            Ok(text) => text.clone(),
            Err(error) => error.to_string(),
        };
        (
            result.is_ok(),
            text,
            std::fs::read_to_string(&file).unwrap(),
        )
    }

    #[test]
    fn plan_05_required_text() {
        for value in [
            None,
            Some(json!(42)),
            Some(json!(null)),
            Some(json!(false)),
            Some(json!({})),
        ] {
            for (tool, field, mut input) in [
                ("write_file", "content", json!({"path": "f"})),
                (
                    "edit_file",
                    "new_str",
                    json!({"path": "f", "old_str": "keep me "}),
                ),
            ] {
                if let Some(value) = &value {
                    input[field] = value.clone();
                }
                let (ok, text, file) = call(tool, input);
                assert!(!ok, "{tool} {value:?}");
                assert!(text.contains(&format!("needs \"{field}\"")), "{text}");
                assert_eq!(file, "keep me and this", "{tool} {value:?}");
            }
        }
        let (ok, _, file) = call(
            "edit_file",
            json!({"path": "f", "old_str": "keep me ", "new_str": ""}),
        );
        assert!(ok);
        assert_eq!(file, "and this");
        assert!(call("write_file", json!({"path": "f", "content": ""})).0);
    }

    #[test]
    fn plan_05_every_defined_tool_is_dispatched() {
        for (name, _) in crate::api::client::builtin_tool_schemas() {
            let output = call(&name, json!({})).1;
            assert!(!output.contains("Unknown tool"), "{name}: {output}");
        }
        assert!(call("shell", json!({})).1.contains("Unknown tool"));
    }
}
