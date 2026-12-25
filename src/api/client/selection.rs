//! The tools of a request, chosen once: by what is permitted and by what the task needs. The
//! instructions, the count, the identity of the prefix, the check of a call and both request
//! builders ask here and nowhere else.
use super::ApiClient;
use super::tools::{canonical_tool_name, is_readonly_tool, tool_definitions};
use crate::runtime::backend::{ToolPolicy, ToolSet};
use serde_json::Value;

/// Not in the full set, whose requests stay the ones of the earlier measurements.
const ON_REQUEST: [&str; 1] = ["compare_records"];
/// Enough to find a place, to read it and to change it.
const TARGETED: [&str; 4] = ["read_file", "apply_patch", "edit_file", "search_files"];

fn permitted(policy: ToolPolicy, name: &str) -> bool {
    match policy {
        ToolPolicy::Full => true,
        ToolPolicy::Plan => is_readonly_tool(name),
        ToolPolicy::Chat => false,
    }
}

fn needed(set: &ToolSet, name: &str) -> bool {
    let more = match set {
        ToolSet::Full => return !ON_REQUEST.contains(&name),
        ToolSet::FullWith(more) => {
            return !ON_REQUEST.contains(&name) || more.iter().any(|one| one == name);
        }
        ToolSet::Targeted(more) => more,
    };
    let named = |name: &str| more.iter().any(|one| one == name);
    // A long Git result ends with a cursor. Without this tool nobody could use it.
    let pages = name == "git_output" && more.iter().any(|one| one.starts_with("git_"));
    TARGETED.contains(&name) || named(name) || pages
}

fn name_of(tool: &Value) -> &str {
    tool["name"].as_str().unwrap_or_default()
}

/// In the order of the registry. The tools of other servers come last.
pub(super) fn select(policy: ToolPolicy, set: &ToolSet, extra: &[Value]) -> Vec<Value> {
    let all = tool_definitions().as_array().into_iter().flatten();
    let chosen = |tool: &&Value| permitted(policy, name_of(tool)) && needed(set, name_of(tool));
    all.chain(extra).filter(chosen).cloned().collect()
}

#[cfg(test)]
pub(super) fn tool_definitions_for_policy(policy: ToolPolicy, extra: &[Value]) -> Value {
    Value::Array(select(policy, &ToolSet::Full, extra))
}

#[cfg(test)]
pub(super) fn tool_definitions_chat_compat_for_policy(
    policy: ToolPolicy,
    extra: &[Value],
) -> Value {
    super::tools::wrap_as_chat_compat_functions(&select(policy, &ToolSet::Full, extra))
}

impl ApiClient {
    #[cfg(test)]
    pub(crate) fn with_tools(self, set: ToolSet) -> Self {
        *self.tool_set.write().unwrap() = set;
        self
    }

    pub(crate) fn selected_tools(&self) -> Vec<Value> {
        let set = self.tool_set.read().expect("tool set lock poisoned");
        select(self.tool_policy, &set, &self.extra_tool_definitions)
    }

    fn registered(&self, name: &str) -> bool {
        let all = tool_definitions().as_array().into_iter().flatten();
        let mut all = all.chain(&self.extra_tool_definitions);
        all.any(|tool| name_of(tool) == name)
    }

    /// Why a registered tool may not run now. A name that nobody registered is for dispatch.
    pub(crate) fn refused_tool(&self, name: &str) -> Option<String> {
        let name = canonical_tool_name(name);
        let selected = self.selected_tools();
        if selected.iter().any(|tool| name_of(tool) == name) || !self.registered(name) {
            return None;
        }
        Some(match self.tool_policy {
            ToolPolicy::Chat => "tool use is disabled in chat mode".into(),
            policy if !permitted(policy, name) => {
                format!("tool '{name}' is not available in plan (read-only) mode")
            }
            _ => {
                let names: Vec<&str> = selected.iter().map(name_of).collect();
                format!(
                    "tool '{name}' is not available here. Use {}",
                    names.join(", ")
                )
            }
        })
    }

    /// Adds one tool to the set. Only the user does this, and it cannot go around the
    /// policy. The next request has other tools, so its budget is counted anew.
    pub(crate) fn admit_tool(&self, name: &str) -> Result<(), String> {
        let name = canonical_tool_name(name);
        if !self.registered(name) {
            return Err(format!("no tool is named '{name}'"));
        }
        if !permitted(self.tool_policy, name) {
            return Err(self.refused_tool(name).unwrap_or_default());
        }
        let mut set = self.tool_set.write().expect("tool set lock poisoned");
        if needed(&set, name) {
            return Err(format!("'{name}' is already available"));
        }
        match &mut *set {
            ToolSet::Targeted(more) | ToolSet::FullWith(more) => more.push(name.into()),
            ToolSet::Full => *set = ToolSet::FullWith(vec![name.into()]),
        }
        tracing::info!(target: "vex::prompt", tool = name, "the user admitted a tool");
        Ok(())
    }
}

/// The instructions that name tools name only the ones of this request. With every tool they are
/// the text of `base`, byte for byte.
pub(super) fn guidance(base: &str, tools: &[Value]) -> String {
    let names: Vec<&str> = tools.iter().map(name_of).collect();
    let has = |name: &str| names.contains(&name);
    if names.is_empty() {
        return "You are a coding assistant.\nNo tools are available. Never claim that a file was read or changed or that a command ran.".into();
    }
    let changes = names.iter().any(|name| !is_readonly_tool(name));
    let git = names.iter().any(|name| name.starts_with("git_"));
    let sequence = ["search_files", "read_file", "edit_file", "apply_patch"];
    // Lines about tools that this request does not have.
    let dropped = [
        (
            "Use codebase_search to find",
            !has("codebase_search") && !has("read_file"),
        ),
        ("Prefer search_files", !has("search_files")),
        (
            "For repository summaries",
            !(has("list_files") && has("codebase_search")),
        ),
        ("For edit_file", !has("edit_file")),
        (
            "For large files",
            !(has("write_file") && has("apply_patch")),
        ),
        ("For code edits", !sequence.into_iter().all(has)),
        ("For Rust edits", !changes),
        ("If asked what git tools", !git),
        ("Do not claim unsupported git tools", !git),
    ];
    let mut lines: Vec<String> = Vec::new();
    for line in base.lines() {
        let start = |text: &str| line.starts_with(text);
        if dropped.iter().any(|(text, drop)| *drop && start(text)) {
            continue;
        }
        lines.push(if start("Use codebase_search to find") {
            match (has("codebase_search"), has("read_file")) {
                (true, true) => line.into(),
                (true, false) => first_sentences(line, 2),
                _ => last_sentence(line),
            }
        } else if start("Use list_files/search_files/read_file") {
            let known = ["list_files", "search_files", "read_file"];
            let left: Vec<&str> = known.into_iter().filter(|name| has(name)).collect();
            if left.is_empty() {
                continue;
            }
            line.replacen(&known.join("/"), &left.join("/"), 1)
        } else if start("For edit_file") && !has("write_file") {
            format!("{}.", line.split(';').next().unwrap_or(line))
        } else if start("For read-only requests") && !changes {
            "Every tool here is read-only. Nothing can be changed.".into()
        } else if start("If asked what git tools") {
            only_known(line, &names, "git tools: ")
        } else if start("Available tools are exactly") {
            available(line, &names)
        } else if start("Old tool results") {
            let mut text = line.to_string();
            if !has("git_output") {
                let pages = " Long Git results come in pages: read on with git_output.";
                text = text.replace(pages, "");
            }
            if !changes {
                text = text.replace(" Never repeat a write to see its output.", "");
            }
            text
        } else {
            line.into()
        });
    }
    lines.join("\n")
}

fn first_sentences(line: &str, count: usize) -> String {
    let mut parts = line.split_inclusive(". ").take(count).collect::<String>();
    parts.truncate(parts.trim_end().len());
    parts
}

fn last_sentence(line: &str) -> String {
    line.rsplit_once(". ").map_or(line, |(_, last)| last).into()
}

/// Shortens the list of names after `mark`, up to its full stop. Names that the text does not
/// know come last.
fn only_known(line: &str, names: &[&str], mark: &str) -> String {
    let Some((before, rest)) = line.split_once(mark) else {
        return line.into();
    };
    let (list, after) = rest.split_once('.').unwrap_or((rest, ""));
    let kept: Vec<&str> = list
        .split(", ")
        .filter(|name| names.contains(name))
        .collect();
    format!("{before}{mark}{}.{after}", kept.join(", "))
}

fn available(line: &str, names: &[&str]) -> String {
    const MARK: &str = "exactly: ";
    let mut text = only_known(line, names, MARK);
    if !names.contains(&"run_command") {
        let end = text.find('.').map_or(text.len(), |at| at + 1);
        text.truncate(end);
        text.push_str(" Rely on workspace context and prior tool results (memory).");
    }
    let known: Vec<&str> = line.split([' ', ',', '.']).collect();
    let more: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !known.contains(name))
        .collect();
    if let (false, Some(end)) = (more.is_empty(), text.find('.')) {
        text.insert_str(end, &format!(", {}", more.join(", ")));
    }
    text
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
