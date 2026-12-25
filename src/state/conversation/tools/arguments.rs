//! The one check of a call's arguments. It runs before the user is asked for permission.
use crate::tools::cursor::Cursor;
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
        ("write_file", "content") => &["text", "new_content"],
        ("apply_patch", "patch") => &["diff", "content", "text"],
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
        .map(|(name, mut schema)| {
            // A field that no tool reads would be a silent loss. The rule stays out of the
            // prompt, where every tool would repeat it.
            schema["additionalProperties"] = false.into();
            let validator = jsonschema::validator_for(&schema).expect("built-in tool schema");
            (name, ToolSchema { schema, validator })
        })
        .collect()
});

/// Names the fields as the schema does and checks them. `untyped` marks values that
/// were written between tags: they are only text, so the schema gives them their type. JSON
/// keeps the types it was sent with, also when the model wrote it as text.
/// The text of an error goes back to the model. The names are corrected even then.
pub(crate) fn check_arguments(
    tool: &str,
    input: &mut Value,
    untyped: bool,
    extra_tools: &[Value],
) -> Result<(), String> {
    let tool = crate::api::client::canonical_tool_name(tool);
    let refuse = |reason: String| Err(format!("{tool} did not run: {reason}"));
    let Some(fields) = input.as_object_mut() else {
        return refuse("its arguments must be one JSON object".into());
    };
    if let Some(known) = BUILT_IN.get(tool) {
        if let Err(reason) = use_schema_names(tool, fields, &known.schema) {
            return refuse(reason);
        }
        if untyped && let Err(reason) = give_types(fields, &known.schema) {
            return refuse(reason);
        }
        first_errors(&known.validator, input).or_else(refuse)?;
        write_whole_numbers(input);
        if let Err(reason) = usable_values(tool, input, &known.schema) {
            return refuse(reason);
        }
        if tool == "run_command"
            && let Err(reason) = super::ProgramCall::read(input)
        {
            return refuse(reason.to_string());
        }
        if tool == "apply_patch"
            && let (Some(path), Some(patch)) = (input["path"].as_str(), input["patch"].as_str())
            && let Err(reason) = crate::tools::operator::check_patch(path, patch)
        {
            return refuse(reason.to_string());
        }
        return Ok(());
    }
    let extra = |entry: &&Value| entry["name"] == tool;
    let Some(schema) = extra_tools.iter().find(extra).map(|e| &e["input_schema"]) else {
        return Ok(()); // Dispatch answers for unknown tools.
    };
    if untyped && let Err(reason) = give_types(fields, schema) {
        return refuse(reason);
    }
    match jsonschema::validator_for(schema) {
        Ok(validator) => first_errors(&validator, input).or_else(refuse),
        // Not checked is not the same as correct.
        Err(error) => refuse(format!(
            "its arguments cannot be checked, because its schema is not usable: {error}"
        )),
    }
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
            match fields.get(name) {
                Some(first) if *first != value => {
                    return Err(format!("\"{name}\" and \"{other}\" say different things"));
                }
                _ => fields.insert(name.clone(), value),
            };
        }
        let required = schema["required"]
            .as_array()
            .is_some_and(|list| list.iter().any(|entry| entry == name));
        if !required && fields.get(name).is_some_and(Value::is_null) {
            fields.remove(name); // An optional field without a value.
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
            *value = serde_json::from_str(text.trim())
                .map_err(|_| format!("\"{name}\" must be of type {}", Value::Array(kinds)))?;
        }
    }
    Ok(())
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
        "read_file" => one_place(input)?,
        "compare_records" => two_inputs(input)?,
        // Nobody should be asked to allow it.
        "edit_file" if input["old_str"] == input["new_str"] => {
            return Err("old_str and new_str are the same text, so it changes nothing. Write in new_str how the text shall be.".into());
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
        let git = tool.starts_with("git_");
        let empty = match name.as_str() {
            "content" | "new_str" => false, // An empty file, or text that is taken out.
            "old_str" => text.is_empty(),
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

/// A part of a file is named by its path and lines or by a cursor. The schema has all four fields
/// side by side, because not every model server knows alternatives.
fn one_place(input: &Value) -> Result<(), String> {
    let Some(cursor) = input["cursor"].as_str() else {
        return match input["path"].as_str().map(str::trim) {
            Some("") => Err("\"path\" is empty".into()),
            Some(_) => Ok(()),
            None => Err("it needs \"path\", or \"cursor\" to read on inside a line".into()),
        };
    };
    if Cursor::parse(cursor).is_none() {
        return Err("cursor_malformed: \"cursor\" is not one that a result ended with".into());
    }
    let mixed = ["path", "offset", "limit"].map(|name| !input[name].is_null());
    match mixed.contains(&true) {
        true => Err("cursor_mixed: \"cursor\" goes alone, without path, offset and limit".into()),
        false => Ok(()),
    }
}

/// Two results and the key, or a cursor alone.
fn two_inputs(input: &Value) -> Result<(), String> {
    let fields = ["left", "right", "key"];
    let given = |name: &&str| {
        input[*name]
            .as_str()
            .is_some_and(|text| !text.trim().is_empty())
    };
    match input["cursor"].as_str() {
        None => match fields.iter().find(|name| !given(name)) {
            Some(name) => Err(format!("it needs \"{name}\", or \"cursor\" to read on")),
            None => Ok(()),
        },
        Some(cursor) if Cursor::parse(cursor).is_none() => {
            Err("cursor_malformed: \"cursor\" is not one that a result ended with".into())
        }
        Some(_) if fields.iter().any(|name| !input[*name].is_null()) => {
            Err("cursor_mixed: \"cursor\" goes alone, without left, right and key".into())
        }
        Some(_) => Ok(()),
    }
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

#[cfg(test)]
#[path = "arguments_tests.rs"]
mod tests;
