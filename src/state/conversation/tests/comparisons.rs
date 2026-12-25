//! `compare_records` in a conversation: which results it takes, its pages, and what it says when an
//! input is not the one that was read.
use super::reading::Reader;
use super::*;
use crate::state::conversation::core::Produced;
use crate::state::conversation::results::RoundResults;
use serde_json::Value;

const TIMEOUT: Duration = Duration::from_secs(20);

fn list(ids: std::ops::RangeInclusive<usize>, more: usize) -> String {
    let record = |id| json!({"id": id, "value": id * 3 + more}).to_string();
    format!(
        "[\n{}\n]\n",
        ids.map(record).collect::<Vec<_>>().join(",\n")
    )
}

/// Both files are there, and only the first lines of each were read.
fn two_lists(left: &str, right: &str) -> Reader {
    let mut reader = Reader::new("old.json", left);
    std::fs::write(reader.dir.path().join("new.json"), right).unwrap();
    let client = &reader.manager.client;
    client.admit_tool("compare_records").unwrap();
    for path in ["old.json", "new.json"] {
        reader
            .call(json!({"path": path, "offset": 1, "limit": 2}))
            .unwrap();
    }
    reader
}

/// One call through the real path of a tool, and what the prompt gets.
async fn compare(reader: &mut Reader, id: &str, input: Value, most: usize) -> Result<String> {
    let manager = &mut reader.manager;
    let mut produced = Produced::default();
    let result = manager
        .execute(
            &mut produced,
            None,
            "compare_records",
            &input,
            TIMEOUT,
            None,
        )
        .await;
    let compared = produced.compared.take();
    result?;
    let mut round = RoundResults::new(true, most);
    manager.keep_comparison(id, compared.unwrap());
    let text = manager.show_comparison(id, most).unwrap();
    manager.round = std::mem::take(&mut round);
    Ok(text)
}

fn both() -> Value {
    json!({"left": "old.json", "right": "new.json", "key": "id"})
}

fn next(text: &str) -> Option<String> {
    let (_, rest) = text.lines().next()?.split_once("next cursor ")?;
    Some(rest.trim_end_matches(')').to_string())
}

#[tokio::test]
async fn every_difference_is_on_exactly_one_page() {
    let mut reader = two_lists(&list(1..=500, 0), &list(1..=500, 1));
    let mut text = compare(&mut reader, "c0", both(), 2_000).await.unwrap();
    let totals = "(500 and 500 records: 0 removed, 500 changed, 0 unchanged, 0 added; ";
    let (mut lines, mut pages) = (Vec::new(), 0);
    loop {
        assert!(text.starts_with(totals), "{text}");
        assert!(text.chars().count() <= 2_000);
        lines.extend(text.lines().skip(1).map(String::from));
        pages += 1;
        let Some(cursor) = next(&text) else { break };
        reader.answered();
        let input = json!({ "cursor": cursor });
        let id = format!("c{pages}");
        text = compare(&mut reader, &id, input, 2_000).await.unwrap();
    }
    assert!(pages > 5);
    let wanted = (1..=500).map(|id| {
        let line = id + 1;
        let (old, new) = (id * 3, id * 3 + 1);
        format!("changed {id}, left line {line}, right line {line}: \"value\" {old} -> {new}")
    });
    assert_eq!(lines, wanted.collect::<Vec<_>>());
}

#[tokio::test]
async fn an_input_is_what_the_task_read_or_there_is_no_result() {
    let mut reader = two_lists(&list(1..=5, 0), &list(1..=5, 0));
    let same = compare(&mut reader, "c0", both(), 2_000).await.unwrap();
    assert!(same.contains("5 unchanged, 0 added, end)"), "{same}");

    let unread = json!({"left": "old.json", "right": "third.json", "key": "id"});
    let error = compare(&mut reader, "c1", unread, 2_000).await.unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("reference_unknown: third.json")
    );

    std::fs::write(reader.dir.path().join("new.json"), list(1..=4, 0)).unwrap();
    let error = compare(&mut reader, "c2", both(), 2_000).await.unwrap_err();
    assert!(error.to_string().starts_with("file_changed: new.json"));

    // A list that ends in the middle gives no totals.
    let cut = &list(1..=5, 0)[..60];
    let mut reader = two_lists(&list(1..=5, 0), cut);
    let error = compare(&mut reader, "c3", both(), 2_000).await.unwrap_err();
    assert!(error.to_string().starts_with("records_malformed: new.json"));
}

#[tokio::test]
async fn only_a_cursor_that_a_result_ended_with_goes_on() {
    let mut reader = two_lists(&list(1..=200, 0), &list(1..=200, 1));
    let text = compare(&mut reader, "c0", both(), 2_000).await.unwrap();
    reader.answered();
    let cursor = next(&text).unwrap();
    let (name, at) = cursor.split_once(':').unwrap();
    let other = format!("{name}:{}", at.parse::<usize>().unwrap() + 1);
    let unknown = format!("tx_{}:5", "0".repeat(32));
    for (cursor, reason) in [(other, "cursor_not_issued"), (unknown, "cursor_unknown")] {
        let input = json!({ "cursor": cursor });
        let error = compare(&mut reader, "c1", input, 2_000).await.unwrap_err();
        assert!(error.to_string().starts_with(reason), "{error}");
    }
    // The comparison was made once, so a change of a file does not change its next page.
    std::fs::remove_file(reader.dir.path().join("new.json")).unwrap();
    let input = json!({ "cursor": cursor });
    assert!(compare(&mut reader, "c2", input, 2_000).await.is_ok());
}

/// A cursor counts when the model has it: after an answer to a request that had the page.
#[tokio::test]
async fn a_cursor_that_was_not_sent_leads_nowhere() {
    let mut reader = two_lists(&list(1..=200, 0), &list(1..=200, 1));
    let text = compare(&mut reader, "c0", both(), 2_000).await.unwrap();
    let long = json!({ "cursor": next(&text).unwrap() });
    let error = compare(&mut reader, "c1", long.clone(), 2_000).await;
    let error = error.unwrap_err().to_string();
    assert!(error.starts_with("cursor_not_issued"), "{error}");
    // The request had less room.
    let text = reader.manager.show_comparison("c0", 600).unwrap();
    let sent = json!({ "cursor": next(&text).unwrap() });
    reader.answered();
    assert!(compare(&mut reader, "c2", long, 2_000).await.is_err());
    compare(&mut reader, "c3", sent.clone(), 2_000)
        .await
        .unwrap();
    reader.answered();
    // The same page again with less room takes nothing from the cursor of the longer one.
    compare(&mut reader, "c4", sent.clone(), 600).await.unwrap();
    reader.answered();
    compare(&mut reader, "c5", sent, 2_000).await.unwrap();
}

/// A round later the page is still a page when it has to get shorter.
#[tokio::test]
async fn a_page_of_an_earlier_round_ends_with_a_whole_line_too() {
    let mut reader = two_lists(&list(1..=200, 0), &list(1..=200, 1));
    let text = compare(&mut reader, "c0", both(), 2_000).await.unwrap();
    let result = ContentBlock::ToolResult {
        tool_use_id: "c0".into(),
        content: text,
        is_error: false,
    };
    let mut message = ApiMessage {
        role: "user".into(),
        content: Content::Blocks(vec![result]),
        cache_hint: None,
    };
    reader.manager.round = RoundResults::new(true, 2_000);
    reader.manager.shorten_results_in(&mut message, 600);
    let Content::Blocks(blocks) = &message.content else {
        panic!("blocks");
    };
    let ContentBlock::ToolResult { content, .. } = &blocks[0] else {
        panic!("a result");
    };
    let last = content.lines().last().unwrap();
    assert!(content.chars().count() <= 600);
    let cursor = next(content).unwrap();
    let lines = format!(":{}", content.lines().count() - 1);
    assert!(cursor.ends_with(&lines), "a gap before {cursor}: {content}");
    assert!(
        last.starts_with("changed ") && last.contains(" -> "),
        "{last}"
    );
}

/// The pulse ended before a request had the page, and the page is nowhere in the prompt.
#[tokio::test]
async fn a_cursor_of_an_abandoned_pulse_leads_nowhere() {
    let mut reader = two_lists(&list(1..=200, 0), &list(1..=200, 1));
    reader.manager.ensure_task_doc();
    for path in ["old.json", "new.json"] {
        reader.call(json!({"path": path, "limit": 1})).unwrap();
    }
    let text = compare(&mut reader, "c0", both(), 2_000).await.unwrap();
    let policy = PulseToolPolicy::Default;
    reader.manager.begin_turn_doc("question".into(), policy);
    reader
        .manager
        .abandon_pulse(crate::runtime::PulseOutcome::Cancelled);
    reader.answered();
    let input = json!({ "cursor": next(&text).unwrap() });
    let error = compare(&mut reader, "c1", input, 2_000).await.unwrap_err();
    assert!(
        error.to_string().starts_with("cursor_not_issued"),
        "{error}"
    );
}
