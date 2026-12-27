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
pub(super) fn reads(reader: &Reader) -> Vec<LocatedRead> {
    let files = &reader.manager.tool_operator;
    let path = files.existing_path(&reader.path).unwrap().unwrap();
    let now = Version::of(&path, &Default::default(), &|| Ok(())).unwrap();
    files.reads().reads(&path.canonicalize().unwrap(), &now)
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
        files.edit_file_at("module.rs", old, new)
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

const MISCOPIED: &str =
    "fn patched() {\n    let end = \"\\n\";\n    let had_end = true;\n\n    let new = 1;\n}\n";

/// Without the line itself a small model sent the same text up to seven times.
#[test]
fn edit_mismatch_names_the_line_that_differs() {
    let reader = Reader::new("a.rs", MISCOPIED);
    let told = |old: &str| {
        let error = reader.edit(old).unwrap_err().to_string();
        assert_eq!(reader.text(), MISCOPIED);
        error
    };
    assert_eq!(
        told("    let had_end = true;\n    let end = \"\\n\";"),
        "old_str was not found in a.rs. Its first line is at line 3. Line 4 is empty, but old_str has `let end = \"\\n\";` there. Copy one contiguous snippet, including intervening lines."
    );
    for (old, part) in [
        (
            "let end = \"\\n\";\n\nlet had_end = true;",
            "Line 3 is `let had_end = true;`, but old_str has an empty line there.",
        ),
        (
            "let new = 1;\n}\nfn more() {}",
            "Line 7 is after the end of the file, but old_str has `fn more() {}` there.",
        ),
        ("let missing = 1;", "Find the place with search_files"),
    ] {
        assert!(told(old).contains(part), "{}", told(old));
    }
    let patch = "--- a/a.rs\n+++ b/a.rs\n@@ -3,2 +3,2 @@\n     let had_end = true;\n-    let new = 1;\n+    let new = 2;\n";
    let files = &reader.manager.tool_operator;
    let error = files
        .propose_unified_patch("a.rs", patch)
        .err()
        .unwrap()
        .to_string();
    let part = "Line 4 is empty, but the hunk has `let new = 1;` there.";
    assert!(error.contains(part), "{error}");
    assert_eq!(reader.text(), MISCOPIED);
}

/// Of several places the one that agrees longest is named, and a long line is shortened.
#[test]
fn edit_mismatch_names_the_nearest_place_in_few_characters() {
    let long = "x".repeat(1_500);
    let text = format!("start();\na();\n{long}\nstart();\nb();\nc();\n");
    let reader = Reader::new("a.rs", &text);
    let told = reader.edit("start();\nb();\nd();").unwrap_err().to_string();
    assert!(
        told.contains("Its first line is at line 4. Line 6 is `c();`"),
        "{told}"
    );
    let told = reader.edit(&format!("a();\n{}", "y".repeat(1_500)));
    let told = told.unwrap_err().to_string();
    assert!(
        told.contains("Line 3 is `xxx") && told.len() < 500,
        "{}",
        told.len()
    );
    // Characters, not bytes: a cut inside of a letter would stop the program.
    let wide = "é".repeat(20_000);
    let reader = Reader::new("a.rs", &format!("a();\n{wide}\n"));
    let told = reader.edit("a();\nb();").unwrap_err().to_string();
    assert!(told.contains("Line 2 is `ééé"), "{told}");
    assert!(told.chars().count() < 400, "{}", told.chars().count());
}

#[test]
fn edit_mismatch_gives_no_right_to_edit() {
    let twins = "same();\na();\nb();\nsame();\nc();\n";
    let reader = Reader::new("a.rs", twins);
    let told = reader.edit("same();\nc();\nd();").unwrap_err().to_string();
    assert!(told.contains("Its first line is at line 4."), "{told}");
    assert!(reads(&reader).is_empty());
    reader.refuses("same();");
}

#[test]
fn restoring_original_bytes_after_an_edit_does_not_restore_proof() {
    let (reader, path) = read_second_block();
    let old = reader.text();
    reader.edit("let value = 1;").unwrap();
    fs::write(path, old).unwrap();
    reader.refuses("let value = 1;");
}

/// Both protocols must retain the reason for refusing an edit, even after admission shortens it.
#[tokio::test]
async fn edit_mismatch_survives_the_next_request() {
    use super::super::results::RoundResults;
    use super::known_reads::sent;
    use super::{ApiMessage, Content, ContentBlock, json};

    let path = "src/tools/operator/patch.rs";
    let twice = "same\r\n".repeat(9);
    let source = format!(
        "first\r\n{}\r\nlast\r\n{twice}gap\r\n{twice}",
        "é".repeat(300)
    );
    let missing = "not here\n".repeat(11);
    let patch = "@@ -1,2 +1,2 @@\n first\n-last\n+changed";
    let changed = "changed();\n".repeat(40);
    let new = changed.as_str();
    for (name, old, new, cue) in [
        ("edit_file", missing.as_str(), new, "not found"),
        ("edit_file", twice.as_str(), new, "lines 4, 14"),
        ("edit_file", "first\r\nlast", new, "Line 2"),
        ("apply_patch", patch, new, "Line 2"),
        ("edit_file", "gone", "last\nsame", "offset=3, limit=2"),
    ] {
        let mut reader = Reader::new(path, &source);
        reader.ask(1);
        let files = &reader.manager.tool_operator;
        let (input, error) = if name == "apply_patch" {
            (
                json!({"path": path, "patch": old}),
                files.propose_unified_patch(path, old).err().unwrap(),
            )
        } else {
            (
                json!({"path": path, "old_str": old, "new_str": new}),
                files.edit_file(path, old, new).unwrap_err(),
            )
        };
        assert_eq!(reader.text(), source);
        assert!(reads(&reader).is_empty());
        let mut round = RoundResults::new(true, 2_500);
        let manager = &mut reader.manager;
        manager.add_result("call".into(), name, &input, &Err(error), None, &mut round);
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: Content::Blocks(vec![ContentBlock::ToolUse {
                id: "call".into(),
                name: name.into(),
                input,
                metadata: None,
            }]),
            cache_hint: None,
        });
        manager.api_messages.push(round.message());
        manager.round = round;
        for cap in [1_200, 600, 300] {
            reader.manager.shorten_new_results(0, cap);
            let text = sent(&reader, "call").await;
            assert!(text.chars().count() <= cap);
            if old == "gone" {
                assert!(text.contains("new_str already appears"), "{text}");
            } else {
                assert!(text.contains("contiguous"), "{name} at {cap}: {text}");
            }
            for part in [path, cue, "read_file"] {
                assert!(text.contains(part), "{name} at {cap} lost {part}: {text}");
            }
        }
    }
}

#[test]
fn edit_result_locates_retained_text_without_granting_a_read() {
    use super::{call_tool_routing, json};

    let reader = Reader::new("a.rs", "first\nold\nlast\n");
    let edit = |input| call_tool_routing(&reader.manager.tool_operator, "edit_file", &input);
    let mut input = json!({"path": "a.rs", "old_str": "old\n"});
    assert!(edit(input.clone()).is_err());
    assert_eq!(reader.text(), "first\nold\nlast\n");
    input["new_str"] = json!("old\nnew\n");
    let report = edit(input.clone()).unwrap();
    assert!(
        report.contains("old_str") && report.contains("read_file offset=2, limit=2"),
        "{report}"
    );
    assert_eq!(reader.text(), "first\nold\nnew\nlast\n");
    assert!(reads(&reader).is_empty());
    input["new_str"] = json!("");
    let report = edit(input).unwrap();
    assert!(report.contains("Deleted") && !report.contains("old_str"));
    assert_eq!(reader.text(), "first\nnew\nlast\n");
}

#[test]
fn missing_old_text_locates_a_unique_replacement_without_writing() {
    let text = "first\r\né();\r\nend();\r\nsame();\r\nsame();\r\n";
    let reader = Reader::new("a.rs", text);
    let files = &reader.manager.tool_operator;
    let refused = |new: &str| {
        files
            .edit_file("a.rs", "gone();", new)
            .unwrap_err()
            .to_string()
    };
    let error = refused("é();\nend();");
    assert!(error.contains("new_str already appears"), "{error}");
    assert!(error.contains("read_file offset=2, limit=2"), "{error}");
    for new in ["", " ", "same();", "missing();"] {
        assert!(!refused(new).contains("already appears"));
    }
    assert_eq!(reader.text(), text);
    assert!(reads(&reader).is_empty());
}
