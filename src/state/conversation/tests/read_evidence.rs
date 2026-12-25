//! Which of several equal places an edit may change: only one that the model was given whole, that
//! is still in the prompt, and that is the only one it can have seen.
use super::reading::*;
use super::*;

const TWINS: &str = "same();\na\nb\nc\nd\ne\nf\ng\nh\ni\nsame();\n";

#[test]
fn one_place_that_was_given_and_answered_is_meant() {
    let mut reader = Reader::new("a.rs", TWINS);
    reader.read(11, 1);
    // The model did not answer yet.
    reader.refuses("same();");
    reader.answered();
    assert_eq!(reader.edit("same();").unwrap(), 11);
    // The file is another one now.
    std::fs::write(reader.dir.path().join("a.rs"), TWINS.replace("a\n", "A\n")).unwrap();
    reader.refuses("same();");
}

#[test]
fn a_request_that_was_not_sent_gives_nothing() {
    let mut reader = Reader::new("a.rs", TWINS);
    reader.ask(30_000);
    reader.read(1, 1);
    let Err(error) = reader.manager.admit_request(0, 0) else {
        panic!("there is no room");
    };
    assert!(error.to_string().contains("context_too_small"), "{error}");
    reader.refuses("same();");
    reader.manager.tool_operator.reads().drop_offered();
    reader.answered();
    reader.refuses("same();");
}

#[test]
fn a_part_that_left_the_prompt_gives_nothing() {
    let mut reader = Reader::new("a.rs", TWINS);
    reader.ask(1);
    reader.read(1, 1);
    reader.answered();
    reader.ask(2);
    assert_eq!(reader.manager.compact_with_summary(1, "old turn"), 3);
    reader.refuses("same();");

    let mut reader = Reader::new("a.rs", TWINS);
    reader.ask(1);
    reader.read(1, 1);
    reader.answered();
    let big = "word ".repeat(30_000);
    for (role, content) in [
        ("assistant", Content::Text(big)),
        ("user", Content::Text("tool_result other:\nresult".into())),
    ] {
        reader.manager.api_messages.push(ApiMessage {
            role: role.into(),
            content,
            cache_hint: None,
        });
    }
    reader.read(6, 1);
    let admitted = reader.manager.admit_request(0, 0).unwrap();
    assert_eq!(admitted.cut, Some((7, 3)));
    reader.answered();
    reader.refuses("same();");
}

#[test]
fn another_pulse_or_another_model_has_to_be_given_the_part() {
    let mut reader = Reader::new("a.rs", TWINS);
    reader.read(1, 1);
    reader.answered();
    reader.manager.tool_operator.reads().offer_all_again();
    reader.refuses("same();");
    reader.manager.tool_operator.reads().accept();
    reader.manager.tool_operator.begin_pulse();
    reader.refuses("same();");
    reader.answered();
    reader.refuses("same();");
}

/// A shorter view must not make a text look unique that the model may have seen twice.
#[test]
fn an_edit_needs_a_place_that_is_still_shown_and_was_seen_once() {
    let mut source: Vec<String> = (1..=60)
        .map(|n| format!("let value_{n} = {n}; // {n}"))
        .collect();
    (source[1], source[34]) = ("same();".into(), "same();".into());
    let text = source.join("\n");
    // Both places were in the longer part, then one, which is no longer shown.
    for offset in [1, 10] {
        let mut reader = Reader::new("a.rs", &text);
        reader.read(offset, 40);
        reader.manager.shorten_new_results(0, 600);
        reader.answered();
        reader.refuses("same();");
    }
    let mut reader = Reader::new("a.rs", &text);
    reader.read(30, 20);
    reader.answered();
    assert_eq!(reader.edit("same();").unwrap(), 35);
}

/// Only a text that is shown from its first to its last byte can be the one that is meant.
#[test]
fn an_edit_of_a_repeated_text_needs_all_of_it_in_view() {
    let far = "\nlet filler = 0;".repeat(60);
    // Line 2 left the view when the part was shortened to line 1.
    let (a, b) = ("a".repeat(150), "b".repeat(200));
    let text = format!("// {a}\nsame();\n// {b}{far}\nsame();");
    let mut reader = Reader::new("a.rs", &text);
    let id = reader.read(1, 3);
    let first = format!("// {a}\n");
    let only_first = |room: usize| {
        reader.manager.shorten_new_results(0, room);
        payload(&reader.seen(&id)) == first
    };
    assert!((200..450).rev().any(only_first));
    reader.answered();
    reader.refuses("same();");

    // The text is in the part of a long line that was left out.
    let wide = "é".repeat(10_000);
    let text = format!("// {wide}same();{wide}{far}\nsame();");
    let mut reader = Reader::new("a.rs", &text);
    reader.read(1, 1);
    reader.answered();
    reader.refuses("same();");

    // Only the first of two lines was read, then both, by two reads, then both by one.
    let text = format!("one();\ntwo();{far}\none();\ntwo();");
    let mut reader = Reader::new("a.rs", &text);
    for (offset, limit) in [(1, 1), (2, 1)] {
        reader.read(offset, limit);
        reader.answered();
        reader.refuses("one();\ntwo();");
    }
    reader.read(1, 2);
    reader.answered();
    assert_eq!(reader.edit("one();\ntwo();").unwrap(), 1);
}

/// The oldest of many reads is forgotten. Then the others do not say all that was seen.
#[test]
fn a_forgotten_read_leaves_no_guess() {
    let mut reader = Reader::new("a.rs", TWINS);
    for line in [1, 11].into_iter().chain([5; 63]) {
        reader.read(line, 1);
    }
    reader.answered();
    reader.refuses("same();");
}

/// The same lines twice. The second result had less room and shows less.
#[test]
fn a_shorter_result_takes_nothing_from_an_older_one() {
    let filler = format!("// {}\n", "word ".repeat(20)).repeat(10);
    let mut reader = Reader::new("a.rs", &format!("same();\n{filler}same();\n"));
    reader.read(8, 5);
    reader.answered();
    let same_lines = json!({ "path": "a.rs", "offset": 8, "limit": 5 });
    reader.manager.tool_operator.begin_pulse();
    let short = reader.call_as("short", same_lines, true, 400).unwrap();
    assert!(!short.contains("same();"), "{short}");
    reader.answered();
    reader.refuses("same();");
    let file = reader.dir.path().join("a.rs");
    let version =
        crate::tools::source::Version::of(&file, &Default::default(), &|| Ok(())).unwrap();
    let files = &reader.manager.tool_operator;
    let file = files.existing_path("a.rs").unwrap().unwrap();
    let end = std::fs::metadata(&file).unwrap().len();
    assert!(files.reads().has(&file, &version, &(end - 8..end)));
}
