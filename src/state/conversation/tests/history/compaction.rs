use super::*;

#[test]
fn a_cut_keeps_recent_messages_and_nothing_happens_without_pressure() {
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
            content: Content::Text("old-u0".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("old-a0".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("old-u1".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("old-a1".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("recent-u2".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("recent-a2".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("current-u3".to_string()),
            cache_hint: None,
        },
    ];
    let before = manager.api_messages.len();
    let calm = manager.admit_request(6, 0, false).unwrap();
    assert!(calm.cut.is_none() && manager.api_messages.len() == before);

    put_under_pressure(&mut manager);
    let admitted = manager.admit_request(6, 0, false).unwrap();
    assert_eq!(manager.api_messages[0].role, "user");
    assert!(manager.api_messages.len() < before && manager.api_messages.len() > 1);
    let text = |index: usize| format!("{:?}", manager.api_messages[index].content);
    assert!(text(admitted.question).contains("current-u3 word"));
    assert!(text(admitted.question - 1).contains("recent-a2"));

    let kept = manager.api_messages.len();
    let next = manager.admit_request(admitted.question, 0, false).unwrap();
    assert!(next.cut.is_none() && manager.api_messages.len() == kept);
}

#[test]
fn a_cut_preserves_the_current_question() {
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
            content: Content::Text("old-u0".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("old-a0".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text("current-u1".to_string()),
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
            content: Content::Text("intermediate assistant text".to_string()),
            cache_hint: None,
        },
    ];

    put_under_pressure(&mut manager);
    let preserved_index = manager.admit_request(2, 0, false).unwrap().question;

    assert_eq!(preserved_index, 0);
    assert_eq!(manager.api_messages[0].role, "user");
    assert!(format!("{:?}", manager.api_messages[0].content).contains("current-u1"));
}
