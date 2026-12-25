use super::*;
use crate::config::SearchConfig;
use crate::tools::{pulse_ledger::LocatedRead, source::Version};
use std::fs;

fn anchor_fixture() -> String {
    let mut buf = String::new();
    buf.push_str("fn first() {\n    let value = 1;\n}\n");
    for index in 0..5 {
        buf.push_str(&format!(
            "fn padding_top_{index}() {{\n    let unrelated = {index};\n}}\n"
        ));
    }
    buf.push_str("fn second() {\n    let value = 1;\n}\n");
    for index in 0..5 {
        buf.push_str(&format!(
            "fn padding_bottom_{index}() {{\n    let unrelated = {index};\n}}\n"
        ));
    }
    buf.push_str("fn third() {\n    let value = 1;\n}\n");
    buf
}

fn seed_workspace(contents: &str) -> (TempDir, std::path::PathBuf) {
    let workspace = TempDir::new().expect("tempdir");
    let path = workspace.path().join("module.rs");
    fs::write(&path, contents).expect("seed fixture");
    (workspace, path)
}

/// The parts of the file, as it is now, that the model has read.
fn reads(operator: &ToolOperator, path: &std::path::Path) -> Vec<LocatedRead> {
    let now = Version::of(path, &|| Ok(())).unwrap();
    operator.reads().reads(path, &now)
}

fn second_block_offset(fixture: &str) -> usize {
    fixture
        .lines()
        .position(|line| line == "fn second() {")
        .map(|index| index + 1)
        .expect("fixture must contain fn second")
}

#[test]
fn probe_a_anchored_match_resolves_ambiguous_edit() {
    let fixture = anchor_fixture();
    let (workspace, file_path) = seed_workspace(&fixture);
    let operator = ToolOperator::new(workspace.path().to_path_buf());
    let search_config = SearchConfig::default();

    let offset = second_block_offset(&fixture);
    let read_output = call_tool_routing_with_config(
        &operator,
        "read_file",
        &json!({"path": "module.rs", "offset": offset, "limit": 3}),
        &search_config,
        usize::MAX,
    )
    .expect("read_file should succeed");
    assert!(read_output.contains("fn second"));

    let recorded = reads(&operator, &file_path)
        .pop()
        .expect("ledger must record the read");
    assert_eq!(recorded.start_line, offset);

    operator
        .edit_file("module.rs", "    let value = 1;", "    let value = 99;")
        .expect("anchored edit should resolve uniquely inside the read window");

    let edited = fs::read_to_string(&file_path).expect("read edited file");
    assert!(
        edited.contains("fn second() {\n    let value = 99;\n}"),
        "the edit must land on the in-window occurrence"
    );
    assert!(
        edited.contains("fn first() {\n    let value = 1;\n}"),
        "first occurrence (out of window) must be untouched"
    );
    assert!(
        edited.contains("fn third() {\n    let value = 1;\n}"),
        "third occurrence (out of window) must be untouched"
    );
}

#[test]
fn probe_b_ledger_invalidates_after_external_mutation() {
    use filetime::{FileTime, set_file_mtime};

    let fixture = anchor_fixture();
    let (workspace, file_path) = seed_workspace(&fixture);
    set_file_mtime(&file_path, FileTime::from_unix_time(1, 0)).expect("set initial mtime");
    let operator = ToolOperator::new(workspace.path().to_path_buf());
    let search_config = SearchConfig::default();

    let offset = second_block_offset(&fixture);
    call_tool_routing_with_config(
        &operator,
        "read_file",
        &json!({"path": "module.rs", "offset": offset, "limit": 3}),
        &search_config,
        usize::MAX,
    )
    .expect("read_file should succeed");
    assert!(reads(&operator, &file_path).pop().is_some());

    let mutated = format!("// drift inserted before original content\n{fixture}");
    fs::write(&file_path, mutated).expect("rewrite fixture");
    set_file_mtime(&file_path, FileTime::from_unix_time(2, 0)).expect("bump mtime");

    assert!(
        reads(&operator, &file_path).pop().is_none(),
        "external mutation must invalidate the ledger entry by fingerprint"
    );

    let error = operator
        .edit_file("module.rs", "    let value = 1;", "    let value = 99;")
        .expect_err(
            "ambiguous edit must fall back to the uniqueness rule once the anchor is stale",
        );
    let message = format!("{error:#}");
    assert!(
        message.contains("appears") && message.contains("must be unique"),
        "fallback path must surface the existing uniqueness error, got: {message}"
    );
}

#[test]
fn probe_c_ledger_clears_between_pulses() {
    let fixture = anchor_fixture();
    let (workspace, file_path) = seed_workspace(&fixture);
    let mut operator = ToolOperator::new(workspace.path().to_path_buf());
    let search_config = SearchConfig::default();

    let offset = second_block_offset(&fixture);
    call_tool_routing_with_config(
        &operator,
        "read_file",
        &json!({"path": "module.rs", "offset": offset, "limit": 3}),
        &search_config,
        usize::MAX,
    )
    .expect("read_file should succeed");
    assert!(reads(&operator, &file_path).pop().is_some());

    operator.forget_reads();

    assert!(
        reads(&operator, &file_path).pop().is_none(),
        "clearing the ledger between pulses must remove every entry"
    );

    let error = operator
        .edit_file("module.rs", "    let value = 1;", "    let value = 99;")
        .expect_err(
            "with no ledger entry the ambiguous edit must fall back to the uniqueness rule",
        );
    let message = format!("{error:#}");
    assert!(
        message.contains("appears") && message.contains("must be unique"),
        "fallback path must surface the existing uniqueness error, got: {message}"
    );
}

/// The same length and the same time, but another text: the read says nothing about it.
#[test]
fn unchanged_size_and_mtime_do_not_prove_version() {
    use filetime::{FileTime, set_file_mtime};

    let time = FileTime::from_unix_time(1, 0);
    let (workspace, path) = seed_workspace("same\nmark_a\nsame\n");
    set_file_mtime(&path, time).unwrap();
    let operator = ToolOperator::new(workspace.path().to_path_buf());
    let read = json!({"path": "module.rs", "offset": 1, "limit": 1});
    let config = SearchConfig::default();
    call_tool_routing_with_config(&operator, "read_file", &read, &config, usize::MAX).unwrap();
    fs::write(&path, "same\nmark_b\nsame\n").unwrap();
    set_file_mtime(&path, time).unwrap();
    assert!(operator.edit_file("module.rs", "same", "new").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "same\nmark_b\nsame\n");
}
