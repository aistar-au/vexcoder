use crate::runtime::backend::ToolPolicy;
use serde_json::{Value, json};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolSummary {
    pub(crate) name: String,
    pub(crate) description: String,
}

pub(crate) fn builtin_tool_summaries() -> Vec<ToolSummary> {
    let definitions = tool_definitions();
    let Some(entries) = definitions.as_array() else {
        return Vec::new();
    };

    let mut summaries = entries
        .iter()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?.to_string();
            let description = entry.get("description")?.as_str()?.to_string();
            Some(ToolSummary { name, description })
        })
        .collect::<Vec<_>>();
    summaries.sort_by(|left, right| left.name.cmp(&right.name));
    summaries
}

pub(crate) fn builtin_tool_schemas() -> impl Iterator<Item = (String, Value)> {
    tool_definitions()
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| {
            (
                tool["name"]
                    .as_str()
                    .expect("built-in tool name")
                    .to_owned(),
                tool["input_schema"].clone(),
            )
        })
}

pub(super) fn tool_definitions() -> &'static Value {
    static TOOL_DEFINITIONS: OnceLock<Value> = OnceLock::new();

    TOOL_DEFINITIONS
        .get_or_init(|| {
            let mut definitions = json!([
                {
                    "name": "read_file",
                    "description": "Read file content from an explicit non-empty path. For repository overviews, use list_files or codebase_search first. For large files, use offset and limit to read specific line ranges instead of loading the entire file.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string", "description": "Non-empty file path relative to workspace root" },
                            "offset": { "type": "integer", "description": "First line (1-based), default 1. To read on, use the next offset." },
                            "limit": { "type": "integer", "description": "Maximum number of lines. Omit for a part of the default length." },
                            "cursor": { "type": "string", "description": "The next cursor of a result, without other fields" }
                        }
                    }
                },
                {
                    "name": "write_file",
                    "description": "Write file content. Files that exceed the diff-preferred threshold trigger a warning to prefer apply_patch or edit_file; files that exceed the max line limit are rejected outright. Use apply_patch or edit_file for large-file edits.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "content": { "type": "string" }
                        },
                        "required": ["path", "content"]
                    }
                },
                {
                    "name": "apply_patch",
                    "description": "Supply either full-file content or a patch, never both. Change one file with a unified diff, as git diff prints it. Copy a few unchanged lines around each change exactly. The lines find the place, so the numbers after @@ do not have to be right. All hunks are applied or none. Keep Rust edits rustfmt-consistent.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "patch": { "type": "string" },
                            "content": { "type": "string" }
                        },
                        "required": ["path"]
                    }
                },
                {
                    "name": "edit_file",
                    "description": "Replace one unique snippet. Copy old_str exactly from contiguous lines in read_file. Put only the replacement in new_str. For renames, search for every use. Use separate calls for distant lines. Never replace the whole file.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "old_str": { "type": "string", "minLength": 1 },
                            "new_str": { "type": "string" }
                        },
                        "required": ["path", "old_str", "new_str"]
                    }
                },
                {
                    "name": "rename_file",
                    "description": "Rename or move a file within the workspace.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "old_path": { "type": "string" },
                            "new_path": { "type": "string" }
                        },
                        "required": ["old_path", "new_path"]
                    }
                },
                {
                    "name": "list_files",
                    "description": "List files and directories under a path. Omit path to list the workspace root; prefer this for repo overviews before targeted file reads.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "max_entries": { "type": "integer", "minimum": 1, "maximum": 2000 }
                        }
                    }
                },
                {
                    "name": "list_directory",
                    "description": "Alias for list_files. List files and directories under a path, or omit path to list the workspace root.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "max_entries": { "type": "integer", "minimum": 1, "maximum": 2000 }
                        }
                    }
                },
                {
                    "name": "list_dir",
                    "description": "List immediate contents of a workspace directory. Not recursive. Respects .gitignore.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "max_entries": { "type": "integer", "minimum": 1, "maximum": 500 }
                        }
                    }
                },
                {
                    "name": "glob_files",
                    "description": "Return workspace-relative file paths matching a glob pattern. Use * for single-segment wildcards and ** for cross-directory matches. Respects .gitignore.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "pattern": { "type": "string" },
                            "max_results": { "type": "integer", "minimum": 1, "maximum": 200 }
                        },
                        "required": ["pattern"]
                    }
                },
                {
                    "name": "search_files",
                    "description": "Search text across files and return matching lines. Respects .gitignore.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string" },
                            "path": { "type": "string" },
                            "max_results": { "type": "integer", "minimum": 1, "maximum": 200 }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "search",
                    "description": "Alias for search_files. Search text across files and return matching lines.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string" },
                            "path": { "type": "string" },
                            "max_results": { "type": "integer", "minimum": 1, "maximum": 200 }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "git_status",
                    "description": "Show git repository status.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "short": { "type": "boolean" },
                            "path": { "type": "string" }
                        }
                    }
                },
                {
                    "name": "git_diff",
                    "description": "Show git diff for working tree or staged changes.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "cached": { "type": "boolean" },
                            "path": { "type": "string" }
                        }
                    }
                },
                {
                    "name": "git_log",
                    "description": "Show recent git commit history.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "max_count": { "type": "integer", "minimum": 1, "maximum": 100 }
                        }
                    }
                },
                {
                    "name": "git_show",
                    "description": "Show details for a git revision.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "revision": { "type": "string" }
                        },
                        "required": ["revision"]
                    }
                },
                {
                    "name": "git_output",
                    "description": "Read the next page of a saved Git result in this task without running Git again.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "cursor": { "type": "string", "description": "Copy the next cursor from the Git result exactly. Send it alone." }
                        },
                        "required": ["cursor"]
                    }
                },
                {
                    "name": "git_add",
                    "description": "Stage a file or directory for commit.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" }
                        },
                        "required": ["path"]
                    }
                },
                {
                    "name": "git_commit",
                    "description": "Create a commit with the provided message.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "message": { "type": "string" }
                        },
                        "required": ["message"]
                    }
                },
                {
                    "name": "search_content",
                    "description": "Search file contents for a text query within the workspace.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string" },
                            "path_glob": { "type": "string" }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "find_files",
                    "description": "Find files by name pattern within the workspace.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "name_glob": { "type": "string" }
                        },
                        "required": ["name_glob"]
                    }
                },
                {
                    "name": "codebase_search",
                    "description": "Search the codebase for functions, types, and code patterns by name, phrase, or filtered query. Supports quoted phrases plus `+required`, `-excluded`, `path:`, `kind:`, and `lang:` filters. Returns ranked code snippets with file paths and line numbers, and when embeddings are configured it also performs semantic reranking backed by a persisted index under .vex/index/. Prefer this over read_file for exploring unfamiliar code or producing a quick repo overview.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string", "description": "Identifier, phrase, or filtered query using quoted phrases, +required, -excluded, path:, kind:, and lang: filters" },
                            "max_results": { "type": "integer", "description": "Maximum results to return (default 10)", "minimum": 1, "maximum": 50 }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "compare_records",
                    "description": "Compare two lists of JSON records by a key. left and right are files that read_file has read in this task, the old one first; reading the first lines is enough. The result has the totals and then every difference with its line. When it ends with a next cursor, send that cursor alone to read on.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "left": { "type": "string", "description": "Path of the old list" },
                            "right": { "type": "string", "description": "Path of the new list" },
                            "key": { "type": "string", "description": "Field that names a record, for example id" },
                            "cursor": { "type": "string", "description": "The next cursor of a result, without other fields" }
                        }
                    }
                },
                {
                    "name": "run_command",
                    "description": "Run a shell command in the workspace. IMPORTANT: every invocation requires explicit user approval before the command calls. The user must confirm or deny via the approval overlay; no command runs without an affirmative response. Use this only when file and search tools cannot satisfy the need. Aliases run_shell_command, bash, call_command, and call_bash all route to this tool.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "command": { "type": "string", "description": "Program to call" },
                            "args": { "type": "array", "items": { "type": "string" } }
                        },
                        "required": ["command"]
                    }
                }
            ]);
            // The check of a call refuses an unknown field, so each schema says so.
            for tool in definitions.as_array_mut().into_iter().flatten() {
                tool["input_schema"]["additionalProperties"] = false.into();
            }
            definitions
        })
}

pub(super) fn tool_definitions_with_extra(extra: &[Value]) -> serde_json::Value {
    if extra.is_empty() {
        return tool_definitions().clone();
    }
    let mut definitions = tool_definitions().as_array().cloned().unwrap_or_default();
    definitions.extend(extra.iter().cloned());
    Value::Array(definitions)
}

const READONLY_TOOL_NAMES: &[&str] = &[
    "read_file",
    "compare_records",
    "list_files",
    "list_directory",
    "list_dir",
    "glob_files",
    "search_files",
    "search",
    "search_content",
    "find_files",
    "codebase_search",
];

pub(crate) fn is_readonly_tool(name: &str) -> bool {
    READONLY_TOOL_NAMES.contains(&name) || crate::git::GitTool::reads_repository(name)
}

pub(super) fn tool_definitions_for_policy(policy: ToolPolicy, extra: &[Value]) -> Value {
    match policy {
        ToolPolicy::Full => tool_definitions_with_extra(extra),
        ToolPolicy::Plan => {
            let mut defs: Vec<Value> = tool_definitions()
                .as_array()
                .into_iter()
                .flatten()
                .filter(|t| {
                    t.get("name")
                        .and_then(|n| n.as_str())
                        .map(is_readonly_tool)
                        .unwrap_or(false)
                })
                .cloned()
                .collect();

            defs.extend(extra.iter().cloned());
            Value::Array(defs)
        }
        ToolPolicy::Chat => Value::Array(vec![]),
    }
}

#[cfg(test)]
pub(super) fn tool_definitions_chat_compat_for_policy(
    policy: ToolPolicy,
    extra: &[Value],
) -> Value {
    let base = tool_definitions_for_policy(policy, extra);
    wrap_as_chat_compat_functions(&base)
}

pub(super) fn wrap_as_chat_compat_functions(base: &Value) -> Value {
    let converted = base
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .map(|tool| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": tool.get("name").cloned().unwrap_or_else(|| json!("")),
                            "description": tool.get("description").cloned().unwrap_or_else(|| json!("")),
                            "parameters": tool
                                .get("input_schema")
                                .cloned()
                                .unwrap_or_else(|| json!({ "type": "object" })),
                        }
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Value::Array(converted)
}
