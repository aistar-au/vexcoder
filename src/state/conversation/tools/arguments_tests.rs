use super::*;
use serde_json::json;

fn native(tool: &str, mut input: Value) -> Result<Value, String> {
    check_arguments(tool, &mut input, false, &[]).map(|()| input)
}

fn untyped(tool: &str, mut input: Value) -> Result<Value, String> {
    check_arguments(tool, &mut input, true, &[]).map(|()| input)
}

#[test]
fn plan_05_arguments_must_match_the_schema() {
    for (tool, input) in [
        ("run_command", json!({ "command": 42 })),
        ("run_command", json!({ "command": "sh", "zzz": 1 })),
        ("run_command", json!({ "command": "sh", "args": "a" })),
        ("write_file", json!({ "path": "a", "content": 42 })),
        ("write_file", json!({ "path": "a" })),
        (
            "edit_file",
            json!({ "path": "a", "old_str": "x", "new_str": null }),
        ),
        ("read_file", json!({ "path": "a", "offset": "3" })),
        ("read_file", json!(["a"])),
    ] {
        let error = native(tool, input.clone()).expect_err(&input.to_string());
        assert!(error.starts_with(tool), "{error}");
    }
    assert!(
        native("no_such_tool", json!({ "x": 1 })).is_ok(),
        "dispatch answers"
    );
}

#[test]
fn plan_05_other_spellings_become_the_schema_names() {
    let input = json!({ "file_path": "a", "old_string": "x", "replacement": "" });
    let wanted = json!({ "path": "a", "old_str": "x", "new_str": "" });
    assert_eq!(native("edit_file", input).unwrap(), wanted);
    let same = json!({ "path": "a", "file": "a", "limit": null });
    assert_eq!(native("read_file", same).unwrap(), json!({ "path": "a" }));
    assert!(native("read_file", json!({ "path": "a", "file": "b" })).is_err());
    let command = json!({ "cmd": "ls" });
    assert_eq!(native("bash", command).unwrap(), json!({ "command": "ls" }));
}

#[test]
fn plan_05_values_between_tags_get_their_type_from_the_schema() {
    let content = json!({ "path": "00123", "content": "false" });
    assert_eq!(untyped("write_file", content.clone()).unwrap(), content);
    let input = json!({ "command": "sh", "args": "[\"a\", \"b\"]", "shell": "false" });
    let typed = json!({ "command": "sh", "args": ["a", "b"], "shell": false });
    assert_eq!(untyped("run_command", input).unwrap(), typed);
    let line = json!({ "path": "a", "offset": "3" });
    assert_eq!(untyped("read_file", line).unwrap()["offset"], 3);
    assert!(untyped("read_file", json!({ "path": "a", "offset": "" })).is_err());
    assert!(untyped("read_file", json!({ "path": "a", "offset": "x" })).is_err());
}

#[test]
fn plan_05_added_tools_are_checked_too() {
    let extra = [
        json!({ "name": "mcp.a.b", "input_schema": { "type": "object",
        "properties": { "n": { "type": "integer" } }, "required": ["n"] } }),
    ];
    let check = |mut input: Value, untyped| {
        check_arguments("mcp.a.b", &mut input, untyped, &extra).map(|()| input)
    };
    assert_eq!(check(json!({ "n": "7" }), true).unwrap(), json!({ "n": 7 }));
    assert!(check(json!({ "n": "7" }), false).is_err());
    assert!(check(json!({}), false).is_err());
    assert!(
        check(json!({ "n": 7, "more": 1 }), false).is_ok(),
        "its schema is open"
    );
}

#[test]
fn plan_05_a_schema_that_cannot_be_used_refuses_the_call() {
    let extra = [json!({ "name": "mcp.a.b", "input_schema": { "type": "no such type" } })];
    let error = check_arguments("mcp.a.b", &mut json!({}), false, &extra).unwrap_err();
    assert!(error.contains("cannot be checked"), "{error}");
}

#[test]
fn plan_05_a_union_without_text_is_converted() {
    let extra = [json!({ "name": "t", "input_schema": { "type": "object",
        "properties": { "n": { "type": ["integer", "null"] }, "s": { "type": ["string", "null"] } } } })];
    let mut input = json!({ "n": "7", "s": "7" });
    check_arguments("t", &mut input, true, &extra).unwrap();
    assert_eq!(input, json!({ "n": 7, "s": "7" }));
}

#[test]
fn schema_domain_regression() {
    for (name, input) in [
        ("read_file", json!({"path":"x","offset":-1})),
        ("read_file", json!({"path":"x","limit":-1})),
        ("rename_file", json!({"old_path":" ","new_path":"y"})),
        ("edit_file", json!({"path":"a","old_str":"","new_str":"y"})),
        ("edit_file", json!({"path":"a","old_str":"x","new_str":"x"})),
        ("apply_patch", json!({"path":"a","patch":""})),
        // Nobody should be asked to allow a patch that no file can take.
        (
            "apply_patch",
            json!({"path":"a","patch":"@@ -1 +1 @@\n same\n"}),
        ),
        (
            "apply_patch",
            json!({"path":"a","patch":"@@ -1 +1 @@\nsame\n"}),
        ),
        // The three hunks of a live run were like this one.
        (
            "apply_patch",
            json!({"path":"a","patch":"@@ -1,2 +1,2 @@\n x\n-}\n+}\n"}),
        ),
        ("search", json!({"query":"   "})),
        ("find_files", json!({"name_glob":""})),
    ] {
        assert!(native(name, input).is_err(), "{name}");
    }
    native("write_file", json!({"path":"a","content":""})).unwrap();
    native(
        "apply_patch",
        json!({"path":"a","patch":"@@ -1 +1 @@\n-x\n+y\n"}),
    )
    .unwrap();
    // Only the end of the last line is new.
    let end = "@@ -1 +1 @@\n-x\n\\ No newline at end of file\n+x\n";
    native("apply_patch", json!({"path":"a","patch":end})).unwrap();
    native("edit_file", json!({"path":"a","old_str":" ","new_str":""})).unwrap();
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("x"), "alpha\nbeta\ngamma\n").unwrap();
    let op = crate::tools::ToolOperator::new(d.path().to_path_buf());
    let args = native("read_file", json!({"path":"x","offset":2.0,"limit":1.0})).unwrap();
    let number = |name: &str| args[name].as_u64().map(|n| n as usize);
    let (offset, limit) = (number("offset"), number("limit"));
    let text = op.read_file_range("x", offset, limit, 500).unwrap().text();
    assert!(
        text.contains("beta") && !text.contains("alpha") && !text.contains("gamma"),
        "{text}"
    );
}

/// 2.0 is an integer for the schema, and every reader of a number has to see the same one.
#[test]
fn a_whole_number_with_a_fraction_of_zero_is_that_number() {
    for (tool, field) in [
        ("codebase_search", "max_results"),
        ("read_file", "offset"),
        ("git_log", "max_count"),
    ] {
        let mut input = json!({ "path": "a", "query": "b", (field): 2.0 });
        let used: &[&str] = match tool {
            "codebase_search" => &["query", field],
            "read_file" => &["path", field],
            _ => &[field],
        };
        let fields = input.as_object_mut().unwrap();
        fields.retain(|name, _| used.contains(&name.as_str()));
        let read = native(tool, input).unwrap();
        assert_eq!(read[field].as_u64(), Some(2), "{tool}");
    }
    assert!(native("git_log", json!({ "max_count": 2.5 })).is_err());
}

#[test]
fn a_line_number_that_no_file_has_is_refused_and_not_dropped() {
    for name in ["offset", "limit"] {
        for bad in [
            json!(0),
            json!(0.0),
            json!(-1),
            json!(2_147_483_648_u64),
            json!(1e300),
        ] {
            let error = native("read_file", json!({ "path": "a", (name): bad })).unwrap_err();
            assert!(error.contains(&format!("\"{name}\" must")), "{error}");
        }
        for good in [1, 2_147_483_647] {
            assert!(native("read_file", json!({ "path": "a", (name): good })).is_ok());
        }
    }
}

#[test]
fn a_comparison_names_two_results_or_goes_on_alone() {
    let cursor = format!("tx_{}:4", "a".repeat(32));
    let check = |mut input: Value| check_arguments("compare_records", &mut input, false, &[]);
    assert!(check(json!({"left": "a", "right": "b", "key": "id"})).is_ok());
    assert!(check(json!({ "cursor": cursor })).is_ok());
    for (input, reason) in [
        (json!({"left": "a", "key": "id"}), "it needs \"right\""),
        (
            json!({"left": "a", "right": " ", "key": "id"}),
            "it needs \"right\"",
        ),
        (json!({}), "it needs \"left\""),
        (json!({"cursor": "4"}), "cursor_malformed"),
        (json!({"cursor": cursor, "key": "id"}), "cursor_mixed"),
        (
            json!({"left": "a", "right": "b", "key": "id", "where": "x"}),
            "where",
        ),
        (json!({"left": 1, "right": "b", "key": "id"}), "left"),
    ] {
        let told = check(input.clone()).unwrap_err();
        assert!(told.contains(reason), "{input}: {told}");
    }
}
