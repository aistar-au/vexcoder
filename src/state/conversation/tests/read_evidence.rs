//! Which of several equal places an edit may change: only one that the model was given whole, that
//! is still in the prompt, and that is the only one it can have seen.
use super::reading::*;
use super::*;
use crate::state::conversation::prompt_log::RewriteCause;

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
    assert!(short.contains(" bytes from "), "it is given again: {short}");
    assert!(!short.contains("same();"), "{short}");
    reader.answered();
    reader.refuses("same();");
}

/// What an earlier pulse was given is no reason for an edit, so the part has to be given again.
#[test]
fn a_new_pulse_can_read_the_same_lines_and_edit() {
    let mut reader = Reader::new("a.rs", TWINS);
    reader.read(1, 1);
    reader.answered();
    reader.manager.tool_operator.begin_pulse();
    let id = reader.read(1, 1);
    assert_eq!(payload(&reader.seen(&id)), "same();\n");
    reader.answered();
    assert_eq!(reader.edit("same();").unwrap(), 1);
}

/// The second result of the same lines names the lines that are shown, and a line that goes on is
/// given again with the cursor that leads on.
#[test]
fn a_repeated_read_tells_only_what_is_in_the_prompt() {
    let text: String = (1..=60)
        .map(|n| format!("let value_{n} = {n};\n"))
        .collect();
    let mut reader = Reader::new("a.rs", &text);
    let all = json!({ "path": "a.rs" });
    let first = reader.call_as("one", all.clone(), true, 600).unwrap();
    let last = next_offset(&first).unwrap() - 1;
    assert!(last < 40);
    reader.answered();
    let again = reader.call_as("two", all, true, 600).unwrap();
    assert!(again.starts_with("No changes"), "{again}");
    assert!(again.contains(&format!("lines 1-{last}. ")), "{again}");

    let mut reader = Reader::new("a.rs", &"é".repeat(9_000));
    let all = json!({ "path": "a.rs" });
    for id in ["one", "two"] {
        let text = reader.call_as(id, all.clone(), true, 600).unwrap();
        assert!(next_cursor(&text).is_some(), "{text}");
        reader.answered();
    }
}

/// Text that a model wrote itself is no result, also when the bytes are the same.
#[test]
fn a_quoted_part_is_not_in_the_prompt() {
    let mut reader = Reader::new("a.rs", TWINS);
    let input = json!({ "path": "a.rs", "offset": 1, "limit": 1 });
    let text = reader.call_as("one", input, false, 6_000).unwrap();
    reader.answered();
    let quoted = text.split_once(":\n").unwrap().1.to_string();
    let last = reader.manager.api_messages.len() - 1;
    let cause = crate::state::conversation::prompt_log::RewriteCause::BudgetPrune;
    reader
        .manager
        .rewrite_history(cause, last..last + 1, |this| {
            this.api_messages[last].role = "assistant".into();
            this.api_messages[last].content = Content::Text(format!("It says:\n{quoted}"));
        });
    reader.refuses("same();");
}

/// A change that nobody declared is an error in this program, and a test build stops there. It must
/// not leave a wrong edit too, whether the next thing is a request or a change of nothing.
#[test]
fn a_part_that_left_the_prompt_without_a_word_gives_nothing() {
    for request in [true, false] {
        let mut reader = Reader::new("a.rs", TWINS);
        reader.read(1, 1);
        reader.manager.rewrites_before_sending();
        reader.answered();
        reader.manager.api_messages.clear();
        let manager = &mut reader.manager;
        let next = std::panic::AssertUnwindSafe(|| match request {
            true => drop(manager.rewrites_before_sending()),
            false => manager.rewrite_history(RewriteCause::BudgetPrune, 0..0, |_| ()),
        });
        let stopped = std::panic::catch_unwind(next);
        assert_eq!(stopped.is_err(), request);
        reader.refuses("same();");
    }
}

#[test]
fn missing_old_text_locates_a_unique_replacement_without_writing() {
    let text = "first\r\né();\r\nend();\r\nsame();\r\nsame();\r\n";
    let reader = Reader::new("a.rs", text);
    let files = &reader.manager.tool_operator;
    let refused = |old: &str, new: &str| files.edit_file("a.rs", old, new).unwrap_err().to_string();
    // The first line may still match after a successful change.
    for old in ["gone();", "é();\nbefore();"] {
        let error = refused(old, "é();\nend();");
        assert_eq!(
            error,
            "This change may already be in a.rs at line 2. Nothing changed. Check it with read_file offset=2, limit=2. If it is there, go to the next change."
        );
    }
    for new in ["", " ", "same();", "missing();"] {
        assert!(!refused("gone();", new).contains("may already be"));
    }
    assert_eq!(reader.text(), text);
    assert!(super::edit_location_probe::reads(&reader).is_empty());
}
