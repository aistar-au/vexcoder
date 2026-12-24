//! Markdown fences are ordinary text: in answers, in arguments, and where an answer is cut.
use super::*;

const ANSWER: &str = "Run:\n```rust\nfn main() {}\n```\nthen\n```\ncargo run\n```\nThat is all.";

/// One answer in small pieces. `reason` is the end reason in the words of the protocol.
fn text(chat: bool, text: &str, reason: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut send = |value: serde_json::Value| out.push(format!("data: {value}"));
    if !chat {
        send(
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        );
    }
    for part in text.as_bytes().chunks(2) {
        let part = std::str::from_utf8(part).unwrap();
        send(if chat {
            json!({ "id": "m", "choices": [{ "index": 0, "delta": { "content": part } }] })
        } else {
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": part } })
        });
    }
    match reason {
        Some(reason) if chat => send(
            json!({ "id": "m", "choices": [{ "index": 0, "delta": {}, "finish_reason": reason }] }),
        ),
        Some(reason) => {
            send(json!({ "type": "message_delta", "delta": { "stop_reason": reason } }))
        }
        None => {}
    }
    out
}

fn write_call(chat: bool, content: &str) -> Vec<String> {
    let input = json!({ "path": "n.md", "content": content }).to_string();
    let items = if chat {
        vec![
            json!({ "id": "m", "choices": [{ "index": 0, "delta": { "tool_calls": [{ "index": 0, "id": "a",
                "type": "function", "function": { "name": "write_file", "arguments": input } }] } }] }),
            json!({ "id": "m", "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
        ]
    } else {
        vec![
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": "a", "name": "write_file", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": input } }),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" } }),
        ]
    };
    items.iter().map(|item| format!("data: {item}")).collect()
}

async fn run(answers: Vec<Vec<String>>) -> Result<(TempDir, Result<String>)> {
    let dir = tempfile::tempdir()?;
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(answers)));
    let mut manager = ConversationManager::new(client, ToolOperator::new(dir.path().to_path_buf()));
    let outcome = manager.send_message("Explain".into(), None).await;
    Ok((dir, outcome))
}

#[tokio::test]
async fn plan_08_fences_in_answers_and_arguments_stay() -> Result<()> {
    for (chat, reason) in [(true, "stop"), (false, "end_turn")] {
        let (_dir, outcome) = run(vec![text(chat, ANSWER, Some(reason))]).await?;
        assert_eq!(outcome?, ANSWER, "chat: {chat}");

        let done = text(chat, "Done.", Some(reason));
        let (dir, outcome) = run(vec![write_call(chat, ANSWER), done]).await?;
        outcome?;
        assert_eq!(std::fs::read_to_string(dir.path().join("n.md"))?, ANSWER);
    }
    Ok(())
}

#[tokio::test]
async fn plan_08_answer_cut_inside_code_is_no_success() -> Result<()> {
    let open = &ANSWER[..20];
    for (chat, full) in [(true, "length"), (false, "max_tokens")] {
        for reason in [Some(full), None] {
            let (_dir, outcome) = run(vec![text(chat, open, reason)]).await?;
            assert!(outcome.is_err(), "chat: {chat}, reason: {reason:?}");
        }
    }
    Ok(())
}
