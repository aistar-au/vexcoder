use super::*;

#[test]
fn prune_message_history_reanchors_to_user_message() {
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
    manager.prune_message_history(3);
    assert_eq!(manager.api_messages.len(), 2);
    assert_eq!(manager.api_messages[0].role, "user");
    assert_eq!(manager.api_messages[1].role, "assistant");
}

#[test]
fn prune_message_history_preserving_clamps_to_max_api_messages() {
    // Regression for PR #432: with len=20, max_api_messages=14 and preserve_index=5 the
    // anchor heuristic fired (preserve_distance=1) and set keep_start to preserve_index,
    // leaving 15 messages and pushing the next request over the model's context window.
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

    let preserved_index = manager.prune_message_history_preserving(14, 5);

    assert!(
        manager.api_messages.len() <= 14,
        "prune must never exceed max_api_messages; got {}",
        manager.api_messages.len()
    );
    assert_eq!(
        preserved_index, 0,
        "distant anchor returns 0 after the clamp drops it out of window"
    );
}

#[test]
fn history_pruning_and_overflow_compaction_fallback_to_recent_tool_window() {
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

    manager.prune_message_history(4);
    assert_eq!(manager.api_messages.len(), 4);
    assert_eq!(manager.api_messages[0].role, "assistant");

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

    manager.compact_for_context_overflow();
    assert_eq!(manager.api_messages.len(), 4);
    assert_eq!(manager.api_messages[0].role, "assistant");
}

#[test]
fn retry_discards_read_authority_with_the_oldest_exchange() {
    let dir = tempfile::tempdir().unwrap();
    let op = ToolOperator::new(dir.path().into());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let mut manager = ConversationManager::new(client, op.clone());
    manager.push_user_message("task".into(), None);
    manager.push_user_message("retry".into(), None);
    manager.ledger.begin_retry();
    for (n, path) in ["first", "second"].iter().enumerate() {
        std::fs::write(dir.path().join(path), path).unwrap();
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: Content::Text(format!("read {path}")),
            cache_hint: None,
        });
        manager.push_user_message(format!("tool_result read_file: {path}"), None);
        manager
            .ledger
            .delivered_read(&op, n + 1, &json!({"path":path}), path);
    }
    assert_eq!(manager.prune_retry_history(4, 1, 2, "task"), 1);
    assert_eq!(manager.api_messages.len(), 4);
    for path in ["first", "second"] {
        let reason = manager
            .ledger
            .retry_guard(&op, 3, false, "edit_file", &json!({"path":path}));
        assert_eq!(reason.is_some(), path == "first");
    }
}

#[test]
fn retry_restores_the_task_after_compaction() {
    let dir = tempfile::tempdir().unwrap();
    let op = ToolOperator::new(dir.path().into());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let mut manager = ConversationManager::new(client, op);
    let instruction = "Rename a to b.\nKeep the other lines.";
    manager.push_user_message(instruction.into(), None);
    for i in 0..4 {
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: Content::Text(format!("read {i}")),
            cache_hint: None,
        });
        manager.push_user_message(format!("tool_result read_file: {i}"), None);
    }
    manager.compact_for_context_overflow();
    assert!(
        !manager
            .api_messages
            .iter()
            .any(|m| matches!(&m.content, Content::Text(s) if s == instruction))
    );
    let notice = manager.api_messages.len();
    manager.push_user_message("retry".into(), None);
    manager.api_messages.push(ApiMessage {
        role: "assistant".into(),
        content: Content::Text("read latest".into()),
        cache_hint: None,
    });
    manager.push_user_message("tool_result read_file: latest".into(), None);
    assert_eq!(manager.prune_retry_history(4, notice, 1, instruction), 1);
    assert_eq!(manager.api_messages.len(), 4);
    for (msg, (role, text)) in manager.api_messages.iter().zip([
        ("user", instruction),
        ("user", "retry"),
        ("assistant", "read latest"),
        ("user", "tool_result read_file: latest"),
    ]) {
        assert_eq!(msg.role, role);
        assert!(matches!(&msg.content, Content::Text(s) if s == text));
    }
}
