//! The one check of a call's arguments. It runs before the user is asked for permission.
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Other spellings that models use for a field of a built-in tool.
fn other_spellings(tool: &str, field: &str) -> &'static [&'static str] {
    match (tool, field) {
        ("read_file" | "write_file" | "apply_patch" | "edit_file" | "git_add", "path") => {
            &["file_path", "file", "filename"]
        }
        ("list_files" | "list_directory" | "list_dir" | "search_files" | "search", "path") => {
            &["dir", "directory", "root"]
        }
        ("write_file" | "apply_patch", "content") => &["text", "new_content"],
        ("edit_file", "old_str") => &["old_text", "old_string", "find", "search"],
        ("edit_file", "new_str") => &[
            "new_text",
            "new_string",
            "replace",
            "replace_with",
            "replacement",
        ],
        ("rename_file", "old_path") => &["from", "source_path"],
        ("rename_file", "new_path") => &["to", "target_path"],
        ("list_files" | "list_directory" | "list_dir", "max_entries") => &["max_results", "limit"],
        ("glob_files" | "search_files" | "search", "max_results") => &["limit", "max_entries"],
        ("glob_files", "pattern") => &["glob", "query"],
        ("search_files" | "search", "query") => &["pattern", "text", "search", "needle"],
        ("git_commit", "message") => &["msg", "commit_message"],
        ("run_command", "command") => &["program", "cmd"],
        _ => &[],
    }
}

struct ToolSchema {
    schema: Value,
    validator: jsonschema::Validator,
}

static BUILT_IN: LazyLock<BTreeMap<String, ToolSchema>> = LazyLock::new(|| {
    let definitions = crate::api::client::builtin_tool_schemas();
    definitions
        .map(|(name, schema)| {
            let validator = jsonschema::validator_for(&schema).expect("built-in tool schema");
            (name, ToolSchema { schema, validator })
        })
        .collect()
});

use crate::api::stream::{strict_json, text_normaliser::ArgumentSource};
use crate::runtime::ToolPolicy;

/// The only input accepted by the approval and execution paths. No wire
/// representation can directly construct this value.
#[derive(Debug)]
pub(in crate::state::conversation) struct CheckedCall {
    id: String,
    name: String,
    input: Value,
}

impl CheckedCall {
    pub(in crate::state::conversation) fn new(
        id: &str,
        name: &str,
        mut input: Value,
        source: ArgumentSource,
        policy: ToolPolicy,
        extra: &[Value],
    ) -> Result<Self, String> {
        let name = super::normalize_shell_tool_alias(name);
        if id.trim().is_empty() || name.trim().is_empty() {
            return Err("a call needs a name and an identity".into());
        }
        match policy {
            ToolPolicy::Chat => return Err("tool use is disabled in chat mode".into()),
            ToolPolicy::Plan if !super::is_readonly_tool(name) => {
                return Err(format!("{name} is not available in plan (read-only) mode"));
            }
            _ => {}
        }
        check_arguments(name, &mut input, source, extra)
            .map_err(|reason| format!("{name} did not run: {reason}"))?;
        Ok(Self {
            id: id.into(),
            name: name.into(),
            input,
        })
    }

    pub(in crate::state::conversation) fn id(&self) -> &str {
        &self.id
    }
    pub(in crate::state::conversation) fn name(&self) -> &str {
        &self.name
    }
    pub(in crate::state::conversation) fn input(&self) -> &Value {
        &self.input
    }
}

fn check_arguments(
    tool: &str,
    input: &mut Value,
    source: ArgumentSource,
    extra: &[Value],
) -> Result<(), String> {
    let Some(fields) = input.as_object_mut() else {
        return Err("its arguments must be one JSON object".into());
    };
    let mut matches = extra.iter().filter(|e| e["name"] == tool);
    let extra = matches.next();
    if matches.next().is_some() || (extra.is_some() && BUILT_IN.contains_key(tool)) {
        return Err("ambiguous tool definition".into());
    }
    let extension;
    let known = if let Some(known) = BUILT_IN.get(tool) {
        use_schema_names(tool, fields, &known.schema)?;
        if tool == "read_file" || tool == "compare_records" {
            fields.retain(|name, value| {
                !value.is_null() || !matches!(name.as_str(), "cursor" | "path")
            });
        }
        known
    } else if let Some(entry) = extra.filter(|_| tool.starts_with("mcp.")) {
        let schema = entry["input_schema"].clone();
        let validator = jsonschema::validator_for(&schema).map_err(|_| "invalid tool schema")?;
        extension = ToolSchema { schema, validator };
        &extension
    } else {
        return Err("unknown tool".into());
    };

    if source == ArgumentSource::TaggedText {
        give_types(fields, &known.schema)?;
    }
    first_errors(&known.validator, input)?;
    if extra.is_none() {
        write_whole_numbers(input);
        usable_values(tool, input, &known.schema)?;
    }
    Ok(())
}
fn use_schema_names(
    tool: &str,
    fields: &mut Map<String, Value>,
    schema: &Value,
) -> Result<(), String> {
    let Some(known) = schema["properties"].as_object() else {
        return Ok(());
    };
    for name in known.keys() {
        for other in other_spellings(tool, name) {
            if known.contains_key(*other) {
                continue;
            }
            let Some(value) = fields.remove(*other) else {
                continue;
            };
            if fields.insert(name.clone(), value).is_some() {
                return Err(format!("duplicate field \"{name}\" via \"{other}\""));
            }
        }
    }
    Ok(())
}
fn give_types(fields: &mut Map<String, Value>, schema: &Value) -> Result<(), String> {
    for (name, value) in fields {
        let kinds = match &schema["properties"][name.as_str()]["type"] {
            Value::Array(kinds) => kinds.clone(),
            kind => vec![kind.clone()],
        };
        let stays_text = kinds.iter().any(|kind| kind == "string" || kind.is_null());
        if let (false, Some(text)) = (stays_text, value.as_str()) {
            *value = strict_json::parse(text.trim())
                .map_err(|_| format!("\"{name}\" must be of type {}", Value::Array(kinds)))?;
        }
    }
    Ok(())
}

fn first_errors(validator: &jsonschema::Validator, input: &Value) -> Result<(), String> {
    let errors: Vec<String> = validator
        .iter_errors(input)
        .take(3)
        .map(|error| match error.instance_path().to_string() {
            place if place.is_empty() => error.masked().to_string(),
            place => format!("{}: {}", place.trim_start_matches('/'), error.masked()),
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(". "))
    }
}

/// The schema takes 2.0 for an integer. A reader that asks for an integer would find nothing.
fn write_whole_numbers(input: &mut Value) {
    for value in input.as_object_mut().into_iter().flat_map(Map::values_mut) {
        let whole = value
            .as_f64()
            .filter(|n| value.is_f64() && n.fract() == 0.0 && (0.0..=2147483647.0).contains(n));
        if let Some(whole) = whole {
            *value = (whole as u64).into();
        }
    }
}

/// Values of the right type that no tool can use. The schema does not name these rules: each
/// would be in every prompt, and a model server may not know the pattern.
fn usable_values(tool: &str, input: &Value, schema: &Value) -> Result<(), String> {
    match tool {
        "git_output"
            if !super::super::git_output::valid_cursor(
                input["cursor"].as_str().unwrap_or_default(),
            ) =>
        {
            return Err("cursor_malformed: copy the next Git cursor exactly as returned".into());
        }
        "read_file" | "compare_records" => {
            if let Some(cursor) = input["cursor"].as_str() {
                if crate::tools::cursor::Cursor::parse(cursor).is_none() {
                    return Err("cursor_malformed: use the next cursor exactly as returned".into());
                }
                if input.as_object().is_some_and(|fields| fields.len() != 1) {
                    return Err("cursor_mixed: send the cursor by itself".into());
                }
            } else {
                let keys: &[&str] = if tool == "read_file" {
                    &["path"]
                } else {
                    &["left", "right", "key"]
                };
                for key in keys {
                    if input[key]
                        .as_str()
                        .is_none_or(|text| text.trim().is_empty())
                    {
                        return Err(format!("\"{key}\" is required and must be non-empty"));
                    }
                }
            }
        }
        "apply_patch" => match (input["patch"].as_str(), input["content"].as_str()) {
            (Some(patch), None) => crate::tools::operator::check_patch(
                input["path"].as_str().unwrap_or_default(),
                patch,
            )
            .map_err(|error| error.to_string())?,
            (None, Some("")) => return Err("apply_patch requires non-empty content".into()),
            (None, Some(_)) => {}
            (None, None)
                if input["path"]
                    .as_str()
                    .is_some_and(|path| path.contains('\n')) =>
            {
                return Err("path must be one line with only the file path. Send the diff in the separate patch argument.".into());
            }
            _ => return Err("supply exactly one of patch or content".into()),
        },
        // Nobody should be asked to allow it.
        "edit_file" if input["old_str"] == input["new_str"] => {
            return Err("old_str and new_str are identical. Copy old_str from read_file and put only the replacement in new_str.".into());
        }
        _ => {}
    }
    let required = |name: &str| {
        let mut names = schema["required"].as_array().into_iter().flatten();
        names.any(|entry| entry == name)
    };
    for (name, value) in input.as_object().into_iter().flatten() {
        if value.as_f64().is_some_and(|number| number < 0.0) {
            return Err(format!("\"{name}\" must not be negative"));
        }
        // The reader would take the default instead, and show other lines than were asked for.
        let line = tool == "read_file" && (name == "offset" || name == "limit");
        if line
            && value
                .as_f64()
                .is_some_and(|n| !(1.0..=2147483647.0).contains(&n))
        {
            return Err(format!("\"{name}\" must be from 1 to 2147483647"));
        }
        let Some(text) = value.as_str() else {
            continue;
        };
        let git = crate::git::GitTool::from_name(tool).is_some();
        let empty = match name.as_str() {
            "content" | "new_str" => false, // An empty file, or text that is taken out.
            _ => text.trim().is_empty(),
        };
        if empty && (git || required(name)) {
            return Err(format!("\"{name}\" is empty"));
        }
        if git && text.contains('\0') {
            return Err(format!("\"{name}\" has a NUL character"));
        }
        if name == "revision" && text.trim_start().starts_with('-') {
            return Err("\"revision\" names a commit, for example HEAD~1, not an option".into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "arguments_tests.rs"]
mod tests;
