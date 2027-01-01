//! Why a read could not go on from a cursor reaches the model as it was said, with no other advice
//! in its place.
use super::reading::next_cursor;
use super::*;
use serde_json::{Value, json};

/// A session whose model makes one of `calls` in each turn.
fn session(folder: &TempDir, calls: &[Value]) -> ConversationManager {
    let reply = |delta: Value, finish: &str| {
        let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        vec![format!("data: {chunk}\n\ndata: [DONE]\n\n")]
    };
    let turns = calls.iter().enumerate().flat_map(|(at, arguments)| {
        let function = json!({"name":"read_file","arguments":arguments.to_string()});
        let call = json!({"index":0,"id":format!("call_{at}"),"type":"function",
            "function":function});
        let asks = reply(json!({"tool_calls":[call]}), "tool_calls");
        [asks, reply(json!({"content":"end"}), "stop")]
    });
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(turns.collect())));
    ConversationManager::new(client, ToolOperator::new(folder.path().into()))
}

/// A file of one long line, and the cursor at which a first read of it stops.
async fn long_line() -> Result<(TempDir, Value)> {
    let folder = TempDir::new()?;
    std::fs::write(folder.path().join("wide.txt"), "y".repeat(3_000))?;
    let mut probe = session(&folder, &[json!({"path":"wide.txt"})]);
    probe.send_message("Read".into(), None).await?;
    let cursor = next_cursor(&last_result(&probe)).expect("a cursor inside the line");
    Ok((folder, json!({ "cursor": cursor })))
}

/// What the model got for its last call.
fn last_result(manager: &ConversationManager) -> String {
    let blocks = manager
        .api_messages
        .iter()
        .flat_map(|message| match &message.content {
            Content::Blocks(blocks) => blocks.as_slice(),
            Content::Text(_) => &[],
        });
    let mut results = blocks.filter_map(|block| match block {
        ContentBlock::ToolResult { content, .. } => Some(content.clone()),
        _ => None,
    });
    results.next_back().expect("a result of the call")
}

#[tokio::test]
async fn a_cursor_that_no_result_gave_is_told_as_such() -> Result<()> {
    let folder = TempDir::new()?;
    let cursor = format!("tx_{}:5", "a".repeat(32));
    let mut manager = session(&folder, &[json!({ "cursor": cursor })]);
    manager.send_message("Read on".into(), None).await?;

    let reason = format!("cursor_unknown: {cursor}. Read the file with its path and an offset.");
    assert_eq!(
        last_result(&manager),
        format!("read_file did not run: {reason}")
    );
    Ok(())
}

#[tokio::test]
async fn a_cursor_used_twice_is_told_as_such() -> Result<()> {
    let (folder, cursor) = long_line().await?;
    let calls = [json!({"path":"wide.txt"}), cursor.clone(), cursor.clone()];
    let mut manager = session(&folder, &calls);
    for _ in &calls {
        manager.send_message("Read on".into(), None).await?;
    }

    let text = last_result(&manager);
    assert!(
        text.starts_with("read_file did not run: cursor_replayed: "),
        "{text}"
    );
    assert!(!text.contains("Suggested next step"), "{text}");
    Ok(())
}

#[tokio::test]
async fn a_cursor_of_a_changed_file_is_told_as_such() -> Result<()> {
    let (folder, cursor) = long_line().await?;
    let mut manager = session(&folder, &[json!({"path":"wide.txt"}), cursor]);
    manager.send_message("Read".into(), None).await?;
    std::fs::write(folder.path().join("wide.txt"), "z".repeat(3_000))?;
    manager.send_message("Read on".into(), None).await?;

    let text = last_result(&manager);
    assert!(
        text.starts_with("read_file did not run: file_changed: "),
        "{text}"
    );
    assert!(!text.contains("Suggested next step"), "{text}");
    Ok(())
}
