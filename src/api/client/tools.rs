use crate::runtime::approval::Capability;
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

/// Name and argument schema of every built-in tool.
pub(crate) fn builtin_tool_schemas() -> impl Iterator<Item = (String, Value)> {
    let entries = tool_definitions().as_array().into_iter().flatten();
    entries.filter_map(|tool| Some((tool["name"].as_str()?.into(), tool["input_schema"].clone())))
}

pub(super) fn tool_definitions() -> &'static Value {
    static TOOL_DEFINITIONS: OnceLock<Value> = OnceLock::new();

    TOOL_DEFINITIONS
        .get_or_init(|| {
            json!([
                {
                    "name": "read_file",
                    "description": "Read file content from an explicit non-empty path. A long file comes in parts, each with its line range, the length of the file and the next offset. For repository overviews, use list_files or codebase_search first.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string", "description": "Non-empty file path relative to workspace root" },
                            "offset": { "type": "integer", "description": "First line (1-based), default 1. To read on, use the next offset." },
                            "limit": { "type": "integer", "description": "Maximum number of lines. Omit for a part of the default length." }
                        },
                        "required": ["path"]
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
                    "description": "Change one file with a unified diff, as git diff prints it. Copy a few unchanged lines around each change exactly. The lines find the place, so the numbers after @@ do not have to be right. All hunks are applied or none. Keep Rust edits rustfmt-consistent.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "patch": { "type": "string" }
                        },
                        "required": ["path", "patch"]
                    }
                },
                {
                    "name": "edit_file",
                    "description": "Edit existing file by replacing one exact, unique snippet (old_str -> new_str). Keep edits tightly scoped, preserve surrounding style, and keep Rust replacements rustfmt-consistent. Do not send entire-file replacements via this tool.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "old_str": { "type": "string" },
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
                    "description": "Show git status. Short by default: first column staged, second column unstaged, ?? untracked.",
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
                    "description": "Show unstaged changes of tracked files, or with cached=true the staged ones.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "cached": { "type": "boolean" },
                            "path": { "type": "string" }
                        }
                    }
                },
                {
                    "name": "git_output",
                    "description": "Read on in a long Git result. The first line of each page gives the cursor. END marks the last page.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "cursor": { "type": "string", "pattern": "^tx_[0-9a-f]{32}:[0-9]{1,9}$" }
                        },
                        "required": ["cursor"]
                    }
                },
                {
                    "name": "git_log",
                    "description": "Show one commit per line, newest first: its short ID, then its subject. max_count is 10 by default.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "max_count": { "type": "integer", "minimum": 1, "maximum": 100 }
                        }
                    }
                },
                {
                    "name": "git_show",
                    "description": "Show the subject of a commit and the files that it changed. revision is for example HEAD~1.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "revision": { "type": "string" }
                        },
                        "required": ["revision"]
                    }
                },
                {
                    "name": "git_add",
                    "description": "Stage one file or directory for commit.",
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
                    "description": "Commit everything that is staged, with this message.",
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
                    "name": "run_command",
                    "description": "Run a program in the workspace. The user must approve every call. Example: command \"cargo\", args [\"test\", \"--locked\"]. For pipes, redirection or variables set shell to true and put the whole line in command. Use the file and search tools when they are enough.",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "command": { "type": "string", "description": "Program name, or the whole line when shell is true" },
                            "args": { "type": "array", "items": { "type": "string" }, "description": "Arguments, passed unchanged. Not with shell" },
                            "shell": { "type": "boolean", "description": "Default false" }
                        },
                        "required": ["command"]
                    }
                }
            ])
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

/// What a built-in tool does. Permissions, parallel runs, hints and menus follow from this,
/// so a new tool needs its definition above and one line here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolKind {
    Read,
    List,
    Find,
    Search,
    Write,
    Patch,
    GitRead,
    GitWrite,
    Command,
}

/// Other names that models use for a built-in tool.
pub(crate) fn canonical_tool_name(name: &str) -> &str {
    match name {
        "run_shell_command" | "bash" | "call_command" | "call_bash" => "run_command",
        other => other,
    }
}

pub(crate) fn tool_kind(name: &str) -> Option<ToolKind> {
    Some(match canonical_tool_name(name) {
        "read_file" => ToolKind::Read,
        "list_files" | "list_directory" | "list_dir" => ToolKind::List,
        "glob_files" | "find_files" => ToolKind::Find,
        "search" | "search_files" | "search_content" | "codebase_search" => ToolKind::Search,
        "write_file" | "edit_file" | "rename_file" => ToolKind::Write,
        "apply_patch" => ToolKind::Patch,
        "git_status" | "git_diff" | "git_log" | "git_show" | "git_output" => ToolKind::GitRead,
        "git_add" | "git_commit" => ToolKind::GitWrite,
        "run_command" => ToolKind::Command,
        _ => return None,
    })
}

pub(crate) fn tool_capability(name: &str) -> Option<Capability> {
    use ToolKind::*;
    Some(match tool_kind(name) {
        Some(Read | List | Find | Search | GitRead) => Capability::ReadFile,
        Some(Write) => Capability::WriteFile,
        Some(Patch | GitWrite) => Capability::ApplyPatch,
        Some(Command) => Capability::RunCommand,
        None if name.starts_with("mcp.") => Capability::McpTool,
        None => return None,
    })
}

/// Also false for a name that is not registered.
pub(crate) fn is_readonly_tool(name: &str) -> bool {
    tool_capability(name) == Some(Capability::ReadFile)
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
                        .is_some_and(is_readonly_tool)
                })
                .cloned()
                .collect();

            defs.extend(extra.iter().cloned());
            Value::Array(defs)
        }
        ToolPolicy::Chat => Value::Array(vec![]),
    }
}

pub(super) fn tool_definitions_chat_compat_for_policy(
    policy: ToolPolicy,
    extra: &[Value],
) -> Value {
    let base = tool_definitions_for_policy(policy, extra);
    wrap_as_chat_compat_functions(&base)
}

fn wrap_as_chat_compat_functions(base: &Value) -> Value {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn description_of_read_file_promises_no_whole_file() {
        let tools = tool_definitions().as_array().unwrap();
        let read = tools.iter().find(|tool| tool["name"] == "read_file");
        let read = read.unwrap().to_string();
        assert!(read.contains("next offset") && !read.contains("all remaining"));
    }

    #[test]
    fn plan_05_every_defined_tool_has_one_classification() {
        let mut names: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (name, _) in builtin_tool_schemas() {
            let capability = tool_capability(&name).expect("a defined tool without a kind");
            names.entry(capability.label()).or_default().push(name);
        }
        for list in names.values_mut() {
            list.sort();
        }
        // Permissions are written out, so a wrong line in `tool_kind` is seen here.
        assert_eq!(
            names["write-file"],
            ["edit_file", "rename_file", "write_file"]
        );
        assert_eq!(
            names["apply-patch"],
            ["apply_patch", "git_add", "git_commit"]
        );
        assert_eq!(names["run-command"], ["run_command"]);
        assert_eq!(
            names["read-file"],
            [
                "codebase_search",
                "find_files",
                "git_diff",
                "git_log",
                "git_output",
                "git_show",
                "git_status",
                "glob_files",
                "list_dir",
                "list_directory",
                "list_files",
                "read_file",
                "search",
                "search_content",
                "search_files",
            ]
        );
        assert_eq!(tool_capability("bash"), Some(Capability::RunCommand));
        assert_eq!(tool_capability("mcp.files.read"), Some(Capability::McpTool));
        for unknown in ["shell", "read_files", ""] {
            assert_eq!(tool_capability(unknown), None);
            assert!(!is_readonly_tool(unknown));
        }
    }
}
