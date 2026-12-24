use super::*;

#[test]
fn a_cut_leaves_a_user_message_first() {
    let executor = ToolOperator::new(std::path::PathBuf::from("."));
    let mut manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        executor,
    );
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("u0".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("a0".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("a1".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("u1".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("a2".to_string()),
            cache_hint: None,
        },
    ];
    put_under_pressure(&mut manager);
    assert_eq!(manager.admit_request(3, 0, false).unwrap().question, 0);
    assert_eq!(manager.api_messages.len(), 2);
    assert_eq!(manager.api_messages[0].role, "user");
    assert_eq!(manager.api_messages[1].role, "assistant");
}

#[test]
fn a_cut_never_leaves_more_than_the_window_holds() {
    // Regression for PR #432: 15 messages stayed and the next request was over the window.
    let executor = ToolOperator::new(std::path::PathBuf::from("."));
    let mut manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        executor,
    );
    manager.api_messages = (0..20)
        .map(|i| ApiMessage {
            role: if i % 2 == 0 { "user" } else { "assistant" }.to_string(),
            content: Content::Text(format!("msg-{i}")),
            cache_hint: None,
        })
        .collect();

    manager.client.learn_window(8_192);
    for message in &mut manager.api_messages {
        let Content::Text(text) = &mut message.content else {
            continue;
        };
        text.push_str(&" word".repeat(600));
    }
    let admitted = manager.admit_request(4, 0, false).unwrap();
    assert!(admitted.prompt <= manager.client.budget().prompt);
    let question = &manager.api_messages[admitted.question].content;
    assert!(matches!(question, Content::Text(text) if text.starts_with("msg-4 word")));
}

#[test]
fn a_cut_keeps_the_question_and_the_newest_exchange() {
    let executor = ToolOperator::new(std::path::PathBuf::from("."));
    let mut manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        executor,
    );
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("original prompt".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("<function=read_file>".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("tool_result read_file:\nchunk one".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("<function=read_file>".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("tool_result read_file:\nchunk two".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("<function=read_file>".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("tool_result read_file:\nchunk three".to_string()),
            cache_hint: None,
        },
    ];

    put_under_pressure(&mut manager);
    assert_eq!(manager.admit_request(0, 0, false).unwrap().question, 0);
    let text = |index: usize| format!("{:?}", manager.api_messages[index].content);
    assert!(text(0).contains("original prompt"));
    let last = manager.api_messages.len() - 1;
    assert!(last < 6 && manager.api_messages[1].role == "assistant");
    assert!(text(last).contains("chunk three") && !text(2).contains("chunk one"));
}
