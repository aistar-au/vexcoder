use super::*;

#[tokio::test]
async fn context_overflow_retries_even_after_proactive_compaction() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let success = MockApiClient::new(vec![vec![
        r#"data: {"choices":[{"delta":{"content":"done"},"finish_reason":"stop"}]}"#.to_string(),
    ]]);
    let client = ApiClient::new_mock(Arc::new(OverflowThenSuccessProducer {
        calls: Arc::clone(&calls),
        success,
    }));
    let mut manager = ConversationManager::new_mock(client, HashMap::new()).with_compaction_config(
        crate::config::CompactionConfig {
            enabled: true,
            threshold_percent: 1,
            keep_recent_turns: 2,
            summary_max_tokens: 32,
        },
    );
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("old user context".repeat(200)),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("old assistant context".repeat(200)),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("recent user context".repeat(200)),
            cache_hint: None,
        },
    ];

    let result = manager.send_message("say done".to_string(), None).await?;

    assert_eq!(result, "done");
    assert_eq!(*calls.lock().unwrap(), 2, "must retry once after overflow");
    Ok(())
}

#[tokio::test]
async fn context_overflow_retries_with_a_shorter_history_until_it_fits() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let initial = MockApiClient::new(vec![structured_tool_call_response("file.txt")]);
    let success = MockApiClient::new(vec![vec![
        r#"data: {"choices":[{"delta":{"content":"done"},"finish_reason":"stop"}]}"#.to_string(),
    ]]);
    let client = ApiClient::new_mock(Arc::new(ToolCallThenOverflowUntilMessageCountProducer {
        calls: Arc::clone(&calls),
        max_messages: 3,
        initial,
        success,
    }));
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert("file.txt".to_string(), "hello".to_string());
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses);
    for pulse in 0..6 {
        manager.api_messages.push(ApiMessage {
            role: "user".to_string(),
            content: Content::Text(format!("request {pulse}{}", " word".repeat(200))),
            cache_hint: None,
        });
        manager.api_messages.push(ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("answer".to_string()),
            cache_hint: None,
        });
    }

    let result = manager
        .send_message("What is in file.txt?".to_string(), None)
        .await?;

    assert_eq!(result, "done");
    assert_eq!(
        *calls.lock().unwrap(),
        4,
        "must cut again when the first cut was not enough"
    );
    assert_eq!(
        manager.api_messages.len(),
        4,
        "question, call, result and answer"
    );
    let question = format!("{:?}", manager.api_messages[0].content);
    assert!(question.contains("What is in file.txt?"));
    Ok(())
}

#[tokio::test]
async fn context_overflow_retries_reset_after_successful_tool_rounds() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let client = ApiClient::new_mock(Arc::new(MultiRoundOverflowProducer {
        calls: Arc::clone(&calls),
    }));
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert("file1.txt".to_string(), "one".to_string());
    mock_tool_responses.insert("file2.txt".to_string(), "two".to_string());
    mock_tool_responses.insert("file3.txt".to_string(), "three".to_string());
    mock_tool_responses.insert("file4.txt".to_string(), "four".to_string());
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses);
    for pulse in 0..6 {
        manager.api_messages.push(ApiMessage {
            role: "user".to_string(),
            content: Content::Text(format!("request {pulse}{}", " word".repeat(200))),
            cache_hint: None,
        });
        manager.api_messages.push(ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("answer".to_string()),
            cache_hint: None,
        });
    }

    let result = manager
        .send_message("What is in file1.txt?".to_string(), None)
        .await?;

    assert_eq!(result, "done");
    assert_eq!(
        *calls.lock().unwrap(),
        9,
        "each successful tool round must restore overflow retry budget for the next round"
    );
    Ok(())
}
