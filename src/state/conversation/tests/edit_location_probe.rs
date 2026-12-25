use super::reading::*;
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

/// The parts of the file, as it is now, that the model has read.
fn reads(reader: &Reader) -> Vec<LocatedRead> {
    let files = &reader.manager.tool_operator;
    let path = files.existing_path(&reader.path).unwrap().unwrap();
    let now = Version::of(&path, &Default::default(), &|| Ok(())).unwrap();
    files.reads().reads(&path, &now)
}

/// The model has read the second of three equal blocks.
fn read_second_block() -> (Reader, std::path::PathBuf) {
    let fixture = anchor_fixture();
    let mut reader = Reader::new("module.rs", &fixture);
    let offset = second_block_offset(&fixture);
    let id = reader.read(offset, 3);
    reader.answered();
    assert!(payload(&reader.seen(&id)).starts_with("fn second"));
    let read = reads(&reader).pop().expect("the read is known");
    assert_eq!(read.lines, (offset, offset + 2));
    let path = reader.dir.path().join("module.rs");
    (reader, path)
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
    let (reader, _) = read_second_block();
    let edit = |old, new| {
        let files = &reader.manager.tool_operator;
        files.edit_file("module.rs", old, new)
    };
    edit("    let value = 1;", "    let value = 99;").unwrap();
    let edited = reader.text();
    assert!(edited.contains("fn second() {\n    let value = 99;\n}"));
    for other in ["first", "third"] {
        let block = format!("fn {other}() {{\n    let value = 1;\n}}");
        assert!(edited.contains(&block), "{other} was not read");
    }
}

#[test]
fn probe_b_ledger_invalidates_after_external_mutation() {
    use filetime::{FileTime, set_file_mtime};

    let (reader, path) = read_second_block();
    let changed = format!(
        "// drift inserted before original content\n{}",
        reader.text()
    );
    fs::write(&path, changed).unwrap();
    set_file_mtime(&path, FileTime::from_unix_time(2, 0)).unwrap();
    assert!(reads(&reader).is_empty());
    reader.refuses("    let value = 1;");
}

#[test]
fn probe_c_ledger_clears_between_pulses() {
    let (mut reader, _) = read_second_block();
    reader.manager.tool_operator.begin_pulse();
    let read = reads(&reader)
        .pop()
        .expect("the lines are still in the prompt");
    assert_eq!(read.shown, None, "and they are no reason for an edit");
    reader.refuses("    let value = 1;");
    reader.manager.clear_messages();
    assert!(reads(&reader).is_empty());
    reader.refuses("    let value = 1;");
}

/// The same length and the same time, but another text: the read says nothing about it.
#[test]
fn unchanged_size_and_mtime_do_not_prove_version() {
    use filetime::{FileTime, set_file_mtime};

    let time = FileTime::from_unix_time(1, 0);
    let mut reader = Reader::new("module.rs", "same\nmark_a\nsame\n");
    let path = reader.dir.path().join("module.rs");
    set_file_mtime(&path, time).unwrap();
    reader.read(1, 1);
    reader.answered();
    fs::write(&path, "same\nmark_b\nsame\n").unwrap();
    set_file_mtime(&path, time).unwrap();
    reader.refuses("same");
}
