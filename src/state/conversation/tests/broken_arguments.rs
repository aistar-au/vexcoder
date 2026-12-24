//! The same broken arguments end the same way on both protocols, for the user and for the model.
use super::cut_answers::{call, ended};
use super::*;
use crate::runtime::task_document::PulseOutcome;

/// One call over chat-compat. The reason says that the call is complete.
fn chat_call(input: serde_json::Value) -> Vec<String> {
    let frame = |delta, reason: Option<&str>| {
        let choice = json!({ "index": 0, "delta": delta, "finish_reason": reason });
        format!("data: {}", json!({ "id": "m", "choices": [choice] }))
    };
    let call = json!({ "index": 0, "id": "a",
        "function": { "name": "write_file", "arguments": input } });
    vec![
        frame(json!({ "tool_calls": [call] }), None),
        frame(json!({}), Some("tool_calls")),
        "data: [DONE]".into(),
    ]
}

/// One answer. A second request would get an empty one and end the pulse as completed.
fn once(answer: Vec<String>) -> Vec<Vec<String>> {
    vec![answer, ended(vec![], "end_turn")]
}

/// All that the calls of a pulse leave behind, without their random names.
async fn left_behind(answers: Vec<Vec<String>>) -> Result<serde_json::Value> {
    let dir = tempfile::tempdir()?;
    let mock = MockApiClient::new(answers);
    let client = ApiClient::new_mock(Arc::new(mock));
    let mut manager = ConversationManager::new(client, ToolOperator::new(dir.path().to_path_buf()));
    let (sender, mut updates) = tokio::sync::mpsc::unbounded_channel();
    let outcome = manager
        .send_message("Write a.txt".into(), Some(&sender))
        .await;
    if let Err(error) = &outcome {
        // As the runtime does after an error.
        let message = error.to_string();
        manager.abandon_pulse(PulseOutcome::Failed { message });
    }
    let mut errors = Vec::new();
    while let Ok(update) = updates.try_recv() {
        if let ConversationStreamUpdate::StreamError(error) = update {
            errors.push(error);
        }
    }
    let pulse = &manager.task_doc().unwrap().completed_turns[0];
    let mut calls = Vec::new();
    for entry in &pulse.entries {
        let mut entry = serde_json::to_value(entry)?;
        if entry["kind"].as_str().unwrap().starts_with("tool_") {
            // The random name, and the place in the pulse, which counts text blocks too.
            let fields = entry.as_object_mut().unwrap();
            fields.retain(|key, _| !matches!(key.as_str(), "id" | "step_id"));
            calls.push(entry);
        }
    }
    Ok(json!({
        "errors": errors,
        "calls": calls,
        "files": std::fs::read_dir(dir.path())?.count(),
        "told": manager.api_messages,
        "pulse": pulse.outcome,
        "returned": outcome.map_err(|error| error.to_string()),
    }))
}

/// The same call over messages-v1 with its arguments in the start of the block.
fn messages_whole(input: &serde_json::Value) -> Vec<String> {
    let mut answer = ended(call("write_file", ""), "tool_use");
    let block = json!({ "type": "tool_use", "id": "a", "name": "write_file", "input": input });
    let start = json!({ "type": "content_block_start", "index": 0, "content_block": block });
    answer[1] = format!("data: {start}");
    answer.remove(2);
    answer
}

#[tokio::test]
async fn plan_05_broken_arguments_have_one_outcome_on_both_protocols() -> Result<()> {
    let refused = "Incomplete provider response cannot authorize a tool call";
    let expected = |input: &serde_json::Value| {
        json!({
            "errors": ["stream error (incomplete_tool_arguments): Tool arguments did not form an object"],
            "calls": [{ "kind": "tool_call", "name": "write_file", "input": input, "status": "pending" }],
            "files": 0,
            // Only the question: no call, no result and no second request.
            "told": [{ "role": "user", "content": "Write a.txt" }],
            "pulse": { "type": "failed", "message": refused },
            "returned": { "Err": refused },
        })
    };
    let not_json = "write a.txt";
    let cut_halfway = r#"{"path":"a.txt","con"#;
    let no_object = r#"["a.txt","new"]"#;
    let mut wrong = Vec::new();
    let mut check = |sent: String, protocol: &str, left, expected: &serde_json::Value| {
        if left != *expected {
            wrong.push(format!("{protocol}, {sent}: {left:#}"));
        }
    };
    for text in [not_json, cut_halfway, no_object, "null"] {
        let chat = left_behind(once(chat_call(text.into()))).await?;
        let messages = ended(call("write_file", text), "tool_use");
        let messages = left_behind(once(messages)).await?;
        check(
            format!("text {text}"),
            "chat-compat",
            chat,
            &expected(&json!({})),
        );
        check(
            format!("text {text}"),
            "messages-v1",
            messages,
            &expected(&json!({})),
        );
    }
    // A value in one piece is no text, so nothing has to be parsed to refuse it.
    for value in [json!(["a.txt", "new"]), json!(7)] {
        let chat = left_behind(once(chat_call(value.clone()))).await?;
        let messages = left_behind(once(messages_whole(&value))).await?;
        check(
            format!("value {value}"),
            "chat-compat",
            chat,
            &expected(&value),
        );
        check(
            format!("value {value}"),
            "messages-v1",
            messages,
            &expected(&value),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

#[tokio::test]
async fn plan_05_null_means_no_arguments_on_both_protocols() -> Result<()> {
    let null = serde_json::Value::Null;
    for answer in [chat_call(null.clone()), messages_whole(&null)] {
        let left = left_behind(once(answer)).await?;
        assert_eq!(left["errors"], json!([]), "{left:#}");
        assert_eq!(left["calls"][0]["input"], json!({}), "{left:#}");
        assert_eq!(left["files"], 0, "write_file needs arguments: {left:#}");
    }
    Ok(())
}

/// A call of more than 1 MiB that the output limit also cuts, in frames below the frame limit.
fn too_large_and_cut(is_chat: bool) -> Vec<String> {
    let part = "x".repeat(400_000);
    let mut answer = call("write_file", r#"{"path":"a.txt","content":""#);
    if is_chat {
        answer = chat_call(r#"{"path":"a.txt","content":""#.into());
        answer.truncate(1);
    }
    let close = if is_chat { None } else { answer.pop() };
    for _ in 0..3 {
        let frame = match is_chat {
            true => json!({ "id": "m", "choices": [{ "index": 0, "delta": { "tool_calls":
                [{ "index": 0, "function": { "arguments": part } }] } }] }),
            false => json!({ "type": "content_block_delta", "index": 0,
                "delta": { "type": "input_json_delta", "partial_json": part } }),
        };
        answer.push(format!("data: {frame}"));
    }
    answer.extend(close);
    if !is_chat {
        return ended(answer, "max_tokens");
    }
    let end = json!({ "index": 0, "delta": {}, "finish_reason": "length" });
    answer.push(format!("data: {}", json!({ "id": "m", "choices": [end] })));
    answer.push("data: [DONE]".into());
    answer
}

/// The errors that the ingress gives for an answer.
fn error_codes(answer: &[String]) -> Result<Vec<String>> {
    let mut parser = crate::api::stream::StreamParser::new();
    let mut envelopes = Vec::new();
    for frame in answer {
        envelopes.extend(parser.process(format!("{frame}\n\n").as_bytes())?);
    }
    envelopes.extend(parser.finish());
    let codes = envelopes.into_iter().filter_map(|item| match item.signal {
        crate::runtime::RuntimeSignal::Error { code, .. } => Some(code),
        _ => None,
    });
    Ok(codes.collect())
}

#[tokio::test]
async fn plan_05_a_call_too_large_and_cut_is_a_cut_call_on_both_protocols() -> Result<()> {
    for is_chat in [true, false] {
        let cut = || too_large_and_cut(is_chat);
        assert_eq!(error_codes(&cut())?, ["tool_arguments_too_large"]);
        // Asked for once more, and the second cut ends the pulse.
        let left = left_behind(vec![cut(), cut(), ended(vec![], "end_turn")]).await?;
        let end = left["returned"]["Err"].as_str().unwrap_or_default();
        assert!(end.starts_with("incomplete_tool_call"), "{left:#}");
        assert_eq!(left["pulse"]["message"], end, "{left:#}");
        assert_eq!(left["errors"], json!([]), "{left:#}");
        assert_eq!(left["files"], 0, "{left:#}");
        let calls = left["calls"].as_array().unwrap();
        assert_eq!(calls.len(), 2, "no result: {left:#}");
        for call in calls {
            assert_eq!(call["kind"], "tool_call", "{left:#}");
            assert_eq!(call["status"], "cancelled", "{left:#}");
        }
        let told = left["told"].to_string();
        assert!(told.len() < 10_000, "none of the text is kept");
        assert_eq!(told.matches("was cut at").count(), 1, "{told}");

        // A model that sends no call the second time ends the pulse normally.
        let left = left_behind(once(cut())).await?;
        assert_eq!(left["pulse"]["type"], "completed", "{left:#}");
        assert_eq!(left["files"], 0, "{left:#}");
    }
    Ok(())
}
