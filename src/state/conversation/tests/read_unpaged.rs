//! A session without a known context size. A result that does not hold all of what was asked for
//! says where the file goes on.
use super::reading::{next_cursor, payload};
use super::*;
use serde_json::{Value, json};
use std::path::Path;

/// What the model gets for `read_file` calls in a session with no read profile, one call a round.
async fn results_of(folder: &Path, calls: &[Value]) -> Result<Vec<String>> {
    let reply = |delta: Value, finish: &str| {
        let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        vec![format!("data: {chunk}\n\ndata: [DONE]\n\n")]
    };
    let mut replies: Vec<_> = calls
        .iter()
        .enumerate()
        .map(|(at, arguments)| {
            let function = json!({"name":"read_file","arguments":arguments.to_string()});
            let call = json!({"index":0,"id":format!("call_{at}"),"type":"function",
                "function":function});
            reply(json!({"tool_calls":[call]}), "tool_calls")
        })
        .collect();
    replies.push(reply(json!({"content":"end"}), "stop"));
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(replies)));
    assert!(client.is_local_endpoint() && !client.targeted_reads());
    let mut manager = ConversationManager::new(client, ToolOperator::new(folder.into()));
    manager.send_message("Read the file".into(), None).await?;
    let blocks = manager
        .api_messages
        .iter()
        .flat_map(|message| match &message.content {
            Content::Blocks(blocks) => blocks.as_slice(),
            Content::Text(_) => &[],
        });
    let results = blocks.filter_map(|block| match block {
        ContentBlock::ToolResult { content, .. } => Some(content.clone()),
        _ => None,
    });
    Ok(results.collect())
}

fn folder_with(name: &str, text: &str) -> Result<TempDir> {
    let folder = TempDir::new()?;
    std::fs::write(folder.path().join(name), text)?;
    Ok(folder)
}

#[tokio::test]
async fn a_read_without_a_context_size_is_cut_only_where_it_can_be_read_on() -> Result<()> {
    // Fifty lines of this length are about twice what one local result may hold.
    // Letters of two and three bytes: a part ends between letters, and its byte count says so.
    let line = |n| format!("{n:03} {}\n", "é漢".repeat(48));
    let source: String = (1..=120).map(line).collect();
    let folder = folder_with("long.txt", &source)?;

    let mut got = String::new();
    let mut offset = 1;
    for _ in 0..12 {
        let call = json!({"path":"long.txt","offset":offset});
        let text = results_of(folder.path(), &[call]).await?.remove(0);
        assert!(
            !text.contains("omitted"),
            "cut without a way to read on:\n{text}"
        );
        got.push_str(payload(&text));
        assert_eq!(
            got,
            source[..got.len()],
            "a part is missing before line {offset}"
        );
        if got.len() == source.len() {
            return Ok(());
        }
        let next = text.split("next offset ").nth(1);
        let next = next.expect("where the file goes on");
        offset = next.split(')').next().unwrap().parse()?;
    }
    panic!("the file did not arrive in twelve reads")
}

#[tokio::test]
async fn a_long_line_is_read_on_with_its_cursor() -> Result<()> {
    let source = format!("start {}\n", "y".repeat(3_000));
    let folder = folder_with("wide.txt", &source)?;
    let first = json!({"path":"wide.txt"});

    let text = results_of(folder.path(), std::slice::from_ref(&first));
    let cursor = next_cursor(&text.await?.remove(0)).expect("a cursor inside the line");
    let both = results_of(folder.path(), &[first, json!({ "cursor": cursor })]).await?;
    assert_eq!([payload(&both[0]), payload(&both[1])].concat(), source);
    Ok(())
}

#[tokio::test]
async fn a_short_read_has_the_same_form_as_a_long_one() -> Result<()> {
    let folder = folder_with("short.txt", "one\ntwo\n")?;

    let call = json!({"path":"short.txt"});
    let text = results_of(folder.path(), &[call]).await?.remove(0);
    assert!(text.starts_with("(short.txt: lines 1-2 of 2, "), "{text}");
    assert!(text.ends_with("end of the file)\none\ntwo\n"), "{text}");
    Ok(())
}

#[tokio::test]
async fn an_empty_file_and_a_place_past_the_end_say_so() -> Result<()> {
    let folder = folder_with("empty.txt", "")?;
    std::fs::write(folder.path().join("one.txt"), "one\n")?;

    let empty = json!({"path":"empty.txt"});
    let past = json!({"path":"one.txt","offset":5});
    let texts = results_of(folder.path(), &[empty, past]).await?;
    assert!(
        texts[0].contains("the file exists and is empty"),
        "{}",
        texts[0]
    );
    assert!(texts[1].contains("past its end"), "{}", texts[1]);
    Ok(())
}

#[tokio::test]
async fn a_range_that_begins_at_zero_is_refused() -> Result<()> {
    let folder = folder_with("one.txt", "one\n")?;

    for field in ["offset", "limit"] {
        let call = json!({"path":"one.txt", field: 0});
        let text = results_of(folder.path(), &[call]).await?.remove(0);
        assert!(text.contains("must be from 1"), "{field}: {text}");
    }
    Ok(())
}
