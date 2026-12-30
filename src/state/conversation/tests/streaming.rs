use super::*;

#[tokio::test]
async fn crit_01_full_protocol_flow_tool_call_and_completion() -> Result<()> {
    let first_sse = vec![
        r#"event: message_start
data: {"type": "message_start", "message": {"id": "msg_mock_01", "type": "message", "role": "assistant", "model": "mock-model", "content": [], "stop_reason": null, "stop_sequence": null, "usage": {"input_tokens": 10, "output_tokens": 1}}}"#.to_string(),
        r#"event: content_block_start
data: {"type": "content_block_start", "index":0,"content_block":{"type":"text","text":""}}"#.to_string(),
        r#"event: content_block_delta
data: {"type": "content_block_delta", "index":0,"delta":{"type":"text_delta","text":"Okay, I can help with that. "}}"#.to_string(),
        r#"event: content_block_start
data: {"type": "content_block_start", "index":1,"content_block":{"type":"tool_use","id":"toolu_mock_01", "name":"read_file","input":{}}}"#.to_string(),
        r#"event: content_block_delta
data: {"type": "content_block_delta", "index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\": \"file.txt\"}"}}"#.to_string(),
        r#"event: content_block_stop
data: {"type": "content_block_stop", "index":1}"#.to_string(),
        r#"event: message_delta
data: {"type": "message_delta", "delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":6}}"#.to_string(),
        r#"event: message_stop
data: {"type": "message_stop"}"#.to_string(),
    ];
    let second_sse = vec![
        r#"event: message_start
data: {"type": "message_start", "message": {"id": "msg_mock_02", "type": "message", "role": "assistant", "model": "mock-model", "content": [], "stop_reason": null, "stop_sequence": null, "usage": {"input_tokens": 10, "output_tokens": 1}}}"#.to_string(),
        r#"event: content_block_start
data: {"type": "content_block_start", "index":0,"content_block":{"type":"text","text":""}}"#.to_string(),
        r#"event: content_block_delta
data: {"type": "content_block_delta", "index":0,"delta":{"type":"text_delta","text":"The content of file.txt is 'Hello from file.txt'"}}"#.to_string(),
        r#"event: message_delta
data: {"type": "message_delta", "delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":10}}"#.to_string(),
        r#"event: message_stop
data: {"type": "message_stop"}"#.to_string(),
    ];
    let client = ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(vec![
        first_sse, second_sse,
    ])))
    .with_structured_tool_protocol();
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert("file.txt".to_string(), "Hello from file.txt".to_string());
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses);

    let final_text = manager
        .send_message("What is in file.txt?".into(), None)
        .await?;
    assert!(final_text.contains("The content of file.txt is 'Hello from file.txt'"));
    assert_eq!(manager.api_messages.len(), 4);
    assert_eq!(manager.api_messages[0].role, "user");
    assert_eq!(manager.api_messages[1].role, "assistant");
    assert_eq!(manager.api_messages[2].role, "user");
    assert_eq!(manager.api_messages[3].role, "assistant");
    Ok(())
}

#[tokio::test]
async fn local_endpoint_retries_once_when_tool_evidence_required() -> Result<()> {
    let tool_less = vec![
        r#"data: {"choices":[{"delta":{"content":"no tool used"},"finish_reason":"stop"}]}"#
            .to_string(),
    ];
    let with_tool = vec![
        r#"data: {"choices":[{"delta":{"content":"","tool_calls":[{"index":0,"id":"call_01","type":"function","function":{"name":"read_file","arguments":""}}]},"finish_reason":null}]}"#.to_string(),
        r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":\"src/main.rs\"}"}}]},"finish_reason":null}]}"#.to_string(),
        r#"data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#.to_string(),
    ];
    let final_response = vec![
        r#"data: {"choices":[{"delta":{"content":"done"},"finish_reason":"stop"}]}"#.to_string(),
    ];
    let client = ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(vec![
        tool_less,
        with_tool,
        final_response,
    ])));
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    let result = manager.send_message("go".into(), None).await?;
    assert!(!result.is_empty());
    Ok(())
}

#[tokio::test]
async fn local_endpoint_normalizes_tagged_text_tool_calls() -> Result<()> {
    let tagged_tool_call = vec![
                r#"data: {"choices":[{"delta":{"content":"<function=read_file>\n<parameter=path>file.txt</parameter>\n</function>"},"finish_reason":"stop"}]}"#
                        .to_string(),
        ];
    let final_response = vec![
                r#"data: {"choices":[{"delta":{"content":"The file says hello."},"finish_reason":"stop"}]}"#
                        .to_string(),
        ];
    let client = ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(vec![
        tagged_tool_call,
        final_response,
    ])));
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert("file.txt".to_string(), "Hello from file.txt".to_string());
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses);

    let final_text = manager
        .send_message("What is in file.txt?".into(), None)
        .await?;

    assert!(final_text.contains("The file says hello."));
    assert!(
        !final_text.contains("[loop guard]"),
        "unexpected final text: {final_text}"
    );
    assert_eq!(manager.api_messages.len(), 4);
    assert!(matches!(
            &manager.api_messages[1].content,
            Content::Text(text)
                    if text == "<function=read_file>\n<parameter=path>file.txt</parameter>\n</function>"
    ));
    assert!(manager.api_messages.iter().any(|message| {
                message.role == "user"
                        && (matches!(
                                &message.content,
                                Content::Text(text) if text.contains("tool_result read_file")
                        ) || matches!(
                                &message.content,
                                Content::Blocks(blocks)
                                        if blocks.iter().any(|block| matches!(block, ContentBlock::ToolResult { .. }))
                        ))
        }));
    Ok(())
}

#[tokio::test]
async fn repeated_deltas_are_data_and_private_reasoning_is_never_visible() -> Result<()> {
    use crate::state::StreamBlock;
    use tokio::sync::mpsc;
    let xml = "<function=read_file><parameter=path>a</parameter></function>";
    let deltas = [
        "<thi",
        "nk>secret ",
        xml,
        "</thi",
        "nk>",
        "Hello",
        "Hello",
        "",
        "Hello world",
        "!",
        "!",
        "é",
        "\n",
    ];
    let mut frames = deltas
        .iter()
        .map(|part| {
            format!(
                "data: {}",
                json!({"choices":[{"index":0,"delta":{"content":part},"finish_reason":null}]})
            )
        })
        .collect::<Vec<_>>();
    frames.push(r#"data: {"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#.into());
    frames.push("data: [DONE]".into());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![frames])));
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let answer = manager.send_message("hello".into(), Some(&tx)).await?;
    assert_eq!(answer, "HelloHelloHello world!!é\n");
    drop(tx);
    let mut output = String::new();
    let mut starts = 0;
    let mut ends = 0;
    while let Some(update) = rx.recv().await {
        match update {
            ConversationStreamUpdate::BlockStart {
                block: StreamBlock::FinalText { content },
                ..
            } => {
                starts += 1;
                output.push_str(&content);
            }
            ConversationStreamUpdate::BlockDelta { delta, .. } => output.push_str(&delta),
            ConversationStreamUpdate::BlockComplete { .. } => ends += 1,
            ConversationStreamUpdate::BlockStart { .. }
            | ConversationStreamUpdate::ToolApprovalRequest(_) => {
                panic!("private or tool block escaped")
            }
            _ => {}
        }
    }
    assert_eq!((starts, ends), (1, 1));
    assert_eq!(output, answer);
    assert!(
        matches!(&manager.api_messages[1].content,Content::Blocks(blocks)
        if matches!(blocks.as_slice(),[ContentBlock::Text{text,..}] if text==&answer))
    );
    Ok(())
}
