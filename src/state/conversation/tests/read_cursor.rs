//! Reading on inside a long line. Every wrong cursor is refused by name, and before the file is
//! looked at.
use super::reading::*;
use super::*;

fn wide() -> Reader {
    let mut reader = Reader::new("wide.rs", &format!("// {}\nlast", "é".repeat(20_000)));
    reader.manager.ensure_task_doc();
    reader
}

fn on(reader: &mut Reader, cursor: &str) -> Result<String> {
    let id = reader.call(json!({ "cursor": cursor }))?;
    Ok(reader.seen(&id))
}

fn refused(reader: &mut Reader, cursor: &str, name: &str) {
    let error = on(reader, cursor).expect_err(name).to_string();
    assert!(error.starts_with(name), "{name}: {error}");
}

#[test]
fn a_cursor_is_good_once_it_was_sent_and_for_one_use() {
    let mut reader = wide();
    let id = reader.read(1, 1);
    let first = next_cursor(&reader.seen(&id)).unwrap();
    refused(&mut reader, &first, "cursor_not_issued");
    // The prompt had less room, so the model gets another one.
    reader.manager.shorten_new_results(0, 600);
    let sent = next_cursor(&reader.seen(&id)).unwrap();
    reader.answered();
    refused(&mut reader, &first, "cursor_not_issued");

    let text = on(&mut reader, &sent).unwrap();
    let at = sent.split_once(':').unwrap().1;
    assert!(text.contains(&format!(" bytes from {at}, ")), "{text}");
    // It is used as soon as the model has the result and not before.
    on(&mut reader, &sent).unwrap();
    reader.answered();
    refused(&mut reader, &sent, "cursor_replayed");
}

#[test]
fn a_cursor_of_something_else_is_refused_by_name() {
    let mut reader = wide();
    let id = reader.read(1, 1);
    let cursor = next_cursor(&reader.seen(&id)).unwrap();
    reader.answered();
    let foreign = "tx_0123456789abcdef0123456789abcdef:7";
    refused(&mut reader, foreign, "cursor_unknown");
    refused(&mut reader, "tx_12:7", "cursor_malformed");
    let (id, _) = cursor.split_once(':').unwrap();
    refused(&mut reader, &format!("{id}:1"), "cursor_not_issued");
    refused(&mut wide(), &cursor, "cursor_unknown");
    // Another task.
    reader.manager.task_doc = None;
    refused(&mut reader, &cursor, "cursor_unknown");
    reader.manager.clear_messages();
    refused(&mut reader, &cursor, "cursor_unknown");
}

#[test]
fn a_cursor_outlives_its_text_but_not_its_file() {
    let mut reader = wide();
    reader.ask(1);
    let id = reader.read(1, 1);
    let cursor = next_cursor(&reader.seen(&id)).unwrap();
    reader.answered();
    reader.manager.tool_operator.begin_pulse();
    reader.ask(2);
    reader.manager.compact_with_summary(1, "old turn");
    let text = on(&mut reader, &cursor).unwrap();
    assert!(payload(&text).starts_with('é'));
    let next = next_cursor(&text).unwrap();
    reader.answered();
    std::fs::write(reader.dir.path().join("wide.rs"), "x".repeat(50_000)).unwrap();
    refused(&mut reader, &next, "file_changed");
}

#[test]
fn a_cursor_goes_alone() {
    use crate::state::conversation::tools::check_arguments;
    let cursor = "tx_0123456789abcdef0123456789abcdef:192";
    let check = |mut input: serde_json::Value| check_arguments("read_file", &mut input, false, &[]);
    for good in [
        json!({ "cursor": cursor }),
        json!({ "cursor": cursor, "path": null }),
        json!({ "path": "a.rs", "offset": 848, "limit": 25 }),
        json!({ "file_path": "a.rs", "cursor": null }),
    ] {
        assert_eq!(check(good.clone()), Ok(()), "{good}");
    }
    for (wrong, name) in [
        (json!({ "cursor": cursor, "path": "a.rs" }), "cursor_mixed"),
        (json!({ "cursor": cursor, "offset": 2 }), "cursor_mixed"),
        (json!({ "cursor": "192" }), "cursor_malformed"),
        (json!({ "cursor": "" }), "cursor_malformed"),
        (json!({ "cursor": 192 }), "cursor"),
        (json!({}), "\"path\""),
        (json!({ "offset": 3 }), "\"path\""),
        (json!({ "path": "a.rs", "offset": 0 }), "\"offset\""),
        (json!({ "path": "a.rs", "offset": 1.5 }), "offset"),
        (
            json!({ "path": "a.rs", "limit": 2_147_483_648_u64 }),
            "\"limit\"",
        ),
    ] {
        let error = check(wrong.clone()).expect_err(name);
        assert!(error.contains(name), "{wrong}: {error}");
    }
}

/// The other way round, too: a cursor of a file is no place in a Git result.
#[test]
fn git_output_takes_no_cursor_of_a_file() {
    let mut reader = wide();
    let id = reader.read(1, 1);
    let cursor = next_cursor(&reader.seen(&id)).unwrap();
    reader.answered();
    let input = json!({ "cursor": cursor });
    let error = reader.manager.saved_git_output(&input).unwrap_err();
    assert!(error.to_string().contains("No saved"), "{error}");
}

/// The pulse ended before a request had the result, and the result is nowhere in the prompt.
#[test]
fn a_cursor_of_an_abandoned_pulse_leads_nowhere() {
    let mut reader = Reader::new("wide.rs", &"é".repeat(20_000));
    let id = reader.read(1, 1);
    let cursor = next_cursor(&reader.seen(&id)).unwrap();
    reader.manager.ensure_task_doc();
    let policy = PulseToolPolicy::Default;
    reader.manager.begin_turn_doc("question".into(), policy);
    reader.manager.api_messages.clear();
    reader
        .manager
        .abandon_pulse(crate::runtime::PulseOutcome::Cancelled);
    assert_eq!(reader.manager.text_of_read(&id), None);
    reader.answered();
    assert!(reader.call(json!({ "cursor": cursor })).is_err());
}
