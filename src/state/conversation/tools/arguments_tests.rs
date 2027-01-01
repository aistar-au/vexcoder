use super::*;
use ArgumentSource::{Json, TaggedText};
use serde_json::json;

fn checked(name: &str, input: Value, source: ArgumentSource) -> Result<Value, String> {
    CheckedCall::new("runtime-id", name, input, source, ToolPolicy::Full, &[])
        .map(|call| call.input)
}

#[test]
fn edit_input_matches_the_editor() {
    let edit = |old: &str, new: &str| {
        checked(
            "edit_file",
            json!({"path":"a","old_str":old,"new_str":new}),
            Json,
        )
    };
    assert!(edit(" \t\n", "replacement").is_err());
    assert!(edit("line", "line").unwrap_err().contains("read_file"));
    assert_eq!(edit(" line\n", "").unwrap()["new_str"], "");
}

#[test]
fn tag_text_only_takes_types_from_the_schema() {
    let raw = json!({"path":"002","limit":"2"});
    assert!(checked("read_file", raw.clone(), Json).is_err());
    assert_eq!(
        checked("read_file", raw, TaggedText).unwrap(),
        json!({"path":"002","limit":2})
    );
    let command = json!({"command":"cargo","args":"[\"test\",\"--locked\"]"});
    assert!(checked("run_command", command.clone(), Json).is_err());
    assert_eq!(
        checked("run_command", command, TaggedText).unwrap(),
        json!({"command":"cargo","args":["test","--locked"]})
    );
}

#[test]
fn reject_invalid_aliases_types_and_disabled_tools() {
    for (name, input) in [
        ("read_file", json!({"path":"a","file_path":"a"})),
        ("read_file", json!({"file":"a","filename":"a"})),
        ("read_file", json!({"path":"a","offset":0})),
        ("read_file", json!({"path":"a","offset":null})),
        ("read_file", json!({"path":"a","limit":-1})),
        ("read_file", json!({"path":"a","wrong":1})),
        ("read_file", json!({})),
        ("list_files", Value::Null),
        ("run_command", json!({"command":"cargo","args":["test",1]})),
        ("edit_file", json!({"path":"a","old_str":"a","new_str":"a"})),
        ("unknown", json!({})),
        ("mcp.unknown.tool", json!({})),
    ] {
        assert!(
            checked(name, input.clone(), Json).is_err(),
            "{name}: {input}"
        );
    }
    assert_eq!(
        checked("read_file", json!({"file_path":"x","limit":2.0}), Json).unwrap(),
        json!({"path":"x","limit":2})
    );
    assert!(checked("list_files", json!({}), Json).is_ok());
    assert!(
        CheckedCall::new(
            "id",
            "write_file",
            json!({"path":"a","content":"b"}),
            Json,
            ToolPolicy::Plan,
            &[]
        )
        .is_err()
    );
    assert!(
        CheckedCall::new(
            "id",
            "read_file",
            json!({"path":"a"}),
            Json,
            ToolPolicy::Chat,
            &[]
        )
        .is_err()
    );
}

#[test]
fn extension_preserves_string_alternatives_and_rejects_nested_duplicates() {
    let schema = json!({"name":"mcp.local.test","input_schema":{"type":"object","properties":{
        "text":{"type":["string","integer"]},"object":{"type":"object"}
    },"additionalProperties":false}});
    let call = |object| {
        CheckedCall::new(
            "id",
            "mcp.local.test",
            json!({"text":"002","object":object}),
            TaggedText,
            ToolPolicy::Full,
            std::slice::from_ref(&schema),
        )
    };
    assert_eq!(
        call(r#"{"a":1}"#).unwrap().input,
        json!({"text":"002","object":{"a":1}})
    );
    assert!(call(r#"{"a":1,"\u0061":2}"#).is_err());
}

// #510, 8a59e1b5, task-edit/1/tx_13_0001, tx_15_0001 and tx_17_0001.
// src/tools/pages.rs, no rename. The whole diff arrived inside path, and the
// refusal did not say so. The model sent the same call three times.
#[test]
fn a_diff_inside_path_is_named() {
    let call = |input| checked("apply_patch", input, ArgumentSource::Json).unwrap_err();
    for path in [
        "src/a.rs\n<parameter=patch>\n--- a/src/a.rs\n+++ b/src/a.rs",
        "<parameter=path>\nsrc/a.rs",
    ] {
        let error = call(json!({ "path": path }));
        assert!(error.contains("path must be one line"), "{error}");
        assert!(error.contains("separate patch argument"), "{error}");
        assert!(!error.contains("<parameter"), "{error}");
    }
    let error = call(json!({"path":"src/a.rs"}));
    assert!(error.contains("supply exactly one of patch or content"));
}

#[test]
fn every_advertised_schema_refuses_the_fields_that_the_check_refuses() {
    let open: Vec<String> = crate::api::client::builtin_tool_schemas()
        .filter(|(_, schema)| schema["additionalProperties"] != false)
        .map(|(name, _)| name)
        .collect();
    assert!(open.is_empty(), "open: {open:?}");
}
