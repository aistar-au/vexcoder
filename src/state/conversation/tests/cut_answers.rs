//! A call that was not finished by the provider never reaches a tool.
use super::*;

pub(super) fn call(name: &str, input: &str) -> Vec<String> {
    let delta = json!({ "type": "content_block_delta", "index": 0,
        "delta": { "type": "input_json_delta", "partial_json": input } });
    vec![
        r#"data: {"type":"message_start","message":{"id":"m","role":"assistant","model":"x","content":[]}}"#.into(),
        format!(r#"data: {{"type":"content_block_start","index":0,"content_block":{{"type":"tool_use","id":"a","name":"{name}","input":{{}}}}}}"#),
        format!("data: {delta}"),
        r#"data: {"type":"content_block_stop","index":0}"#.into(),
    ]
}

pub(super) fn ended(mut answer: Vec<String>, reason: &str) -> Vec<String> {
    answer.push(format!(
        r#"data: {{"type":"message_delta","delta":{{"stop_reason":"{reason}"}}}}"#
    ));
    answer.push(r#"data: {"type":"message_stop"}"#.into());
    answer
}

pub(super) async fn run(
    answers: Vec<Vec<String>>,
) -> Result<(TempDir, ConversationManager, Result<String>)> {
    let dir = tempfile::tempdir()?;
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(answers)));
    let mut manager = ConversationManager::new(client, ToolOperator::new(dir.path().to_path_buf()));
    let outcome = manager.send_message("Write a.txt".into(), None).await;
    Ok((dir, manager, outcome))
}

#[tokio::test]
async fn plan_05_cut_call_writes_nothing() -> Result<()> {
    let whole = r#"{"path":"a.txt","content":"new"}"#;
    for answer in [
        call("write_file", whole),
        call("write_file", &whole[..20]),
        ended(call("write_file", whole), "max_tokens"),
    ] {
        let (dir, _, outcome) = run(vec![answer]).await?;
        assert!(outcome.is_err(), "a cut answer is no success");
        assert!(!dir.path().join("a.txt").exists());
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_recorded_write_survives_a_cut_final_answer() -> Result<()> {
    let write = ended(
        call("write_file", r#"{"path":"a.txt","content":"new"}"#),
        "tool_use",
    );
    let half = vec![
        r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.into(),
        r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Do"}}"#.into(),
    ];
    let (dir, manager, outcome) = run(vec![write, half]).await?;
    assert!(outcome.is_err());
    assert_eq!(std::fs::read_to_string(dir.path().join("a.txt"))?, "new");
    let document = serde_json::to_string(&manager.task_doc)?;
    assert_eq!(document.matches("\"tool_call_id\"").count(), 1);
    Ok(())
}

#[tokio::test]
async fn plan_05_other_spelling_writes_and_unknown_field_does_not() -> Result<()> {
    let done = || ended(vec![], "end_turn");
    for (input, wanted) in [
        (r#"{"file_path":"a.txt","text":"new"}"#, true),
        (r#"{"path":"a.txt","content":"new","mode":"append"}"#, false),
        (r#"{"path":"a.txt","content":7}"#, false),
    ] {
        let (dir, _, outcome) =
            run(vec![ended(call("write_file", input), "tool_use"), done()]).await?;
        outcome?;
        assert_eq!(dir.path().join("a.txt").exists(), wanted, "{input}");
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_written_json_keeps_its_types_and_tags_have_none() -> Result<()> {
    // Field, its type, the value as JSON, and the same characters as text.
    let kinds = [
        ("integer", "42", r#""42""#),
        ("boolean", "false", r#""false""#),
        ("string", r#""42""#, "42"),
        ("array", r#"["a"]"#, r#""[\"a\"]""#),
        ("object", r#"{"a":1}"#, r#""{\"a\":1}""#),
    ];
    for (kind, right, wrong) in kinds {
        let json = |value: &str| {
            format!(r#"<tool_call>{{"name":"mcp.a.b","arguments":{{"v":{value}}}}}</tool_call>"#)
        };
        let tags =
            |value: &str| format!("<function=mcp.a.b><parameter=v>{value}</parameter></function>");
        let as_text = right.trim_matches('"');
        let mut cases = vec![
            (json(right), false),
            (json(wrong), true),
            (tags(as_text), false),
        ];
        if kind != "string" {
            cases.push((tags("not this"), true));
            cases.push((tags(""), true));
        }
        for (text, refused) in cases {
            let chunk = |text: &str| {
                let choice = json!({ "delta": { "content": text }, "finish_reason": "stop" });
                vec![format!("data: {}", json!({ "choices": [choice] }))]
            };
            let tool = json!({ "name": "mcp.a.b", "input_schema": { "type": "object",
                "properties": { "v": { "type": kind } }, "required": ["v"] } });
            let answers = MockApiClient::new(vec![chunk(&text), chunk("Done.")]);
            let client =
                ApiClient::new_mock(Arc::new(answers)).with_extra_tool_definitions(vec![tool]);
            let mut manager = ConversationManager::new_mock(client, Default::default());
            manager.send_message("Use the tool".into(), None).await?;
            let history = serde_json::to_string(&manager.api_messages)?;
            assert!(history.contains("mcp.a.b"), "{text}: {history}");
            assert_eq!(
                history.contains("did not run"),
                refused,
                "{text}: {history}"
            );
        }
    }
    Ok(())
}

fn texts(manager: &ConversationManager) -> String {
    serde_json::to_string(&manager.api_messages).unwrap()
}

#[tokio::test]
async fn plan_08_cut_call_is_asked_for_once_more() -> Result<()> {
    let whole = r#"{"path":"a.txt","content":"new"}"#;
    let write = |input: &str, reason: &str| ended(call("write_file", input), reason);
    let done = ended(vec![], "end_turn");
    for cut in [whole, &whole[..20]] {
        let answers = vec![
            write(cut, "max_tokens"),
            write(whole, "tool_use"),
            done.clone(),
        ];
        let (dir, manager, _) = run(answers).await?;
        assert_eq!(std::fs::read_to_string(dir.path().join("a.txt"))?, "new");
        let history = texts(&manager);
        assert_eq!(
            history
                .matches("[tool call cut at the output limit]")
                .count(),
            1
        );
        assert_eq!(history.matches("did not run").count(), 1, "{history}");
        let document = serde_json::to_string(&manager.task_doc)?;
        assert_eq!(document.matches("\"cancelled\"").count(), 1, "{document}");
        assert_eq!(
            document.matches("\"tool_call_id\"").count(),
            1,
            "one result"
        );
        assert!(!document.contains("incomplete_tool_arguments"));

        let answers = vec![
            write(cut, "max_tokens"),
            write(cut, "max_tokens"),
            write(cut, "max_tokens"),
            write(whole, "tool_use"),
            done.clone(),
        ];
        let (dir, mut manager, outcome) = run(answers).await?;
        let error = outcome.expect_err("the second cut ends the pulse");
        assert!(
            error.to_string().starts_with("incomplete_tool_call"),
            "{error}"
        );
        assert!(!dir.path().join("a.txt").exists());
        // The next pulse starts without the earlier cut.
        manager.send_message("Write a.txt".into(), None).await?;
        assert_eq!(std::fs::read_to_string(dir.path().join("a.txt"))?, "new");
    }
    Ok(())
}

#[tokio::test]
async fn plan_08_cancel_after_a_cut_call_keeps_the_earlier_write() -> Result<()> {
    let write = |input: &str, reason: &str| ended(call("write_file", input), reason);
    let whole = r#"{"path":"a.txt","content":"new"}"#;
    let answers = vec![write(whole, "tool_use"), write(whole, "max_tokens")];
    // No third answer: the request for the call fails, as it does when the user cancels.
    let (_dir, mut manager, outcome) = run(answers).await?;
    assert!(outcome.is_err());
    let before = texts(&manager);
    manager.abandon_pulse(crate::runtime::task_document::PulseOutcome::Cancelled);
    assert_eq!(texts(&manager), before, "nothing to repair");
    assert_eq!(before.matches("\"tool_result\"").count(), 1, "{before}");
    assert!(!before.contains("outcome unknown"));
    Ok(())
}
