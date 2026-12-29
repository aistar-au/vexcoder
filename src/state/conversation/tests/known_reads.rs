//! "The text is in an earlier result" may only be said while it is there (issue 502). In two live
//! runs six requests in a row still said so after a cut had taken that text.
use super::reading::*;
use super::*;
use crate::api::client::{ApiClient, ServerInfo};
use crate::state::conversation::old_reads::CLEARED;
use crate::state::conversation::prompt_log::RewriteCause;
use crate::state::conversation::results::NO_CHANGES;

fn file() -> String {
    let mut text = "same();\n".to_string();
    text.extend((2..=60).map(|n| format!("let line_{n} = {n};\n")));
    text + "same();\n"
}

/// The next request has to be shorter than this one. Every change is in the record of the prompts.
pub(super) fn cut(manager: &mut ConversationManager) {
    manager.rewrites_before_sending();
    let now = manager.client.fixed_prompt_tokens() + manager.counted_history();
    manager.refused_prompt = Some(now);
    assert!(manager.admit_request(0, 0).unwrap().cut.is_some());
    let rewrites = manager.rewrites_before_sending();
    assert!(!rewrites.is_empty());
    assert!(
        rewrites
            .iter()
            .all(|one| one.cause == RewriteCause::BudgetPrune)
    );
}

// Each native turn in this fixture has one tool. Inspect both wire shapes by call ID.
pub(super) async fn sent(reader: &Reader, id: &str) -> String {
    let [messages, chat] = ApiClient::sent_messages(&reader.manager.api_messages).await;
    let calls = messages.iter().filter(|m| {
        let call = &m["content"][0];
        call["type"] == "tool_use" && call["id"] == id
    });
    let functions = chat.iter().filter(|m| m["tool_calls"][0]["id"] == id);
    assert_eq!((calls.count(), functions.count()), (1, 1));
    let blocks: Vec<_> = messages
        .iter()
        .map(|m| &m["content"][0])
        .filter(|b| b["type"] == "tool_result" && b["tool_use_id"] == id)
        .collect();
    let tools: Vec<_> = chat
        .iter()
        .filter(|m| m["role"] == "tool" && m["tool_call_id"] == id)
        .collect();
    assert_eq!((blocks.len(), tools.len()), (1, 1));
    assert_eq!(blocks[0]["content"], tools[0]["content"]);
    blocks[0]["content"].as_str().unwrap().to_owned()
}

/// The first 40 lines were read, and the first 20 of them once more.
fn read_again() -> (Reader, String, String) {
    let mut reader = Reader::new("a.rs", &file());
    reader.ask(1);
    let first = reader.read(1, 40);
    reader.answered();
    let again = reader.read(1, 20);
    assert!(reader.seen(&again).starts_with(NO_CHANGES));
    (reader, first, again)
}

#[tokio::test]
async fn a_read_that_is_new_gets_its_text_when_a_cut_takes_the_earlier_one() {
    let (mut reader, first, again) = read_again();
    cut(&mut reader.manager);
    assert_eq!(reader.seen(&first), CLEARED);
    let lines: String = file().split_inclusive('\n').take(20).collect();
    assert_eq!(payload(&reader.seen(&again)), lines);
    assert_eq!(sent(&reader, &first).await, CLEARED);
    assert_eq!(payload(&sent(&reader, &again).await), lines);
    // It counts as read once the model has answered, as every other read.
    reader.refuses("same();");
    reader.answered();
    assert_eq!(reader.edit("same();").unwrap(), 1);
}

#[tokio::test]
async fn a_read_that_was_answered_says_that_the_earlier_text_is_gone() {
    let (mut reader, first, again) = read_again();
    reader.answered();
    reader.read(45, 5);
    cut(&mut reader.manager);
    assert_eq!(reader.seen(&first), CLEARED);
    assert_eq!(reader.seen(&again), CLEARED);
    assert_eq!(sent(&reader, &first).await, CLEARED);
    assert_eq!(sent(&reader, &again).await, CLEARED);
    reader.answered();
    reader.refuses("same();");
}

#[tokio::test]
async fn a_read_still_points_to_the_earlier_text_while_that_is_there() {
    let (mut reader, first, again) = read_again();
    let before = [&first, &again].map(|id| reader.seen(id));
    reader.manager.client.set_server_info(ServerInfo {
        n_ctx: 8_192,
        ..ServerInfo::default()
    });
    assert!(reader.manager.admit_request(0, 0).unwrap().cut.is_none());
    assert_eq!([&first, &again].map(|id| reader.seen(id)), before);
    assert_eq!(sent(&reader, &again).await, before[1]);
    let lines: String = file().split_inclusive('\n').take(40).collect();
    assert_eq!(payload(&sent(&reader, &first).await), lines);
}

#[tokio::test]
async fn a_read_in_the_text_protocol_gets_its_text_too() {
    let mut reader = Reader::new("a.rs", &file());
    reader.ask(1);
    let read = |reader: &mut Reader, id: &str, limit: usize| {
        let input = json!({ "path": "a.rs", "offset": 1, "limit": limit });
        reader.call_as(id, input, false, 6_000).unwrap()
    };
    read(&mut reader, "one", 40);
    reader.answered();
    assert!(read(&mut reader, "two", 20).contains(NO_CHANGES));
    cut(&mut reader.manager);
    let lines: String = file().split_inclusive('\n').take(20).collect();
    for wire in ApiClient::sent_messages(&reader.manager.api_messages).await {
        assert!(!wire.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|t| t.contains(NO_CHANGES))
        }));
        let answer = wire.last().unwrap();
        assert_eq!(answer["role"], "user");
        let page = answer["content"]
            .as_str()
            .unwrap()
            .strip_prefix("tool_result read_file:\n")
            .unwrap();
        assert_eq!(payload(page), lines);
    }
    let sent = serde_json::to_string(&reader.manager.api_messages).unwrap();
    assert!(!sent.contains(NO_CHANGES), "{sent}");
    assert!(
        sent.contains("let line_20 = 20;") && !sent.contains("let line_21 = 21;"),
        "{sent}"
    );
}

#[tokio::test]
async fn serialized_pages_preserve_every_byte_across_a_forced_cut() {
    let prefix: String = (1..=40).map(|n| format!("line {n}: λ\r\n")).collect();
    let source = format!("{prefix}start:{}\r\nlast\tline", "字é".repeat(900));
    for cap in [1200, 600, 300] {
        let mut reader = Reader::new("a.rs", &source);
        reader.ask(1);
        let first = reader.read(1, 40);
        reader.manager.admit_request(0, 0).unwrap();
        let page = sent(&reader, &first).await;
        let mut bytes = payload(&page).to_owned();
        assert_eq!(bytes, prefix);
        reader.answered();

        let mut input = json!({"path":"a.rs", "offset":next_offset(&page).unwrap()});
        let mut visited = std::collections::HashSet::new();
        let mut continued = false;
        loop {
            assert!(visited.insert(input.to_string()), "repeated continuation");
            let id = reader.call(input).unwrap();
            reader.manager.shorten_new_results(0, cap);
            if visited.len() == 1 {
                cut(&mut reader.manager);
                assert_eq!(sent(&reader, &first).await, CLEARED);
            } else {
                reader.manager.admit_request(0, 0).unwrap();
            }
            let page = sent(&reader, &id).await;
            let part = payload(&page);
            assert!(!part.is_empty() && page.chars().count() <= cap);
            assert!(
                source[bytes.len()..].starts_with(part),
                "gap at byte {}",
                bytes.len()
            );
            bytes.push_str(part);
            reader.answered();
            input = match (next_cursor(&page), next_offset(&page)) {
                (Some(cursor), None) => {
                    continued = true;
                    json!({"cursor":cursor})
                }
                (None, Some(offset)) => json!({"path":"a.rs","offset":offset}),
                (None, None) => break,
                _ => panic!("multiple continuations"),
            };
        }
        assert!(continued);
        assert_eq!(bytes.as_bytes(), source.as_bytes());
    }
}
