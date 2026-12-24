use super::*;

fn always_compact() -> crate::config::CompactionConfig {
    crate::config::CompactionConfig {
        enabled: true,
        threshold_percent: 0,
        keep_recent_turns: 1,
        summary_max_tokens: 384,
    }
}

#[tokio::test]
async fn local_endpoint_second_large_turn_uses_a_summary_when_compaction_is_on() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let client = ApiClient::new_mock(Arc::new(CaptureMessagesThenSuccessProducer {
        calls: Arc::clone(&calls),
        seen: Arc::clone(&seen),
    }));
    client.set_server_info(crate::api::client::ServerInfo {
        n_ctx: 16_384,
        ..Default::default()
    });
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert(
        "nightly.yml".to_string(),
        "nightly workflow body".to_string(),
    );
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses)
        .with_compaction_config(always_compact());
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text(
                "read-only do not modify and debug [file: .github/workflows/release.yml]\n"
                    .repeat(180),
            ),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("release analysis ".repeat(220)),
            cache_hint: None,
        },
    ];

    let result = manager
        .send_message(
            "read-only do not modify and debug [file: .github/workflows/nightly.yml]".to_string(),
            None,
        )
        .await?;

    assert_eq!(result, "done");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen.len(),
        1,
        "local proactive compaction should keep only the current user turn plus summary"
    );
    assert_eq!(seen[0].role, "user");
    let Content::Text(text) = &seen[0].content else {
        panic!("expected compacted current prompt as text message");
    };
    assert!(
        text.contains("[conversation summary]"),
        "compacted local second turn must carry a summary prefix; got: {text}"
    );
    assert!(text.contains("[current request]"));
    assert!(
        text.contains(".github/workflows/nightly.yml"),
        "current prompt must remain present after proactive compaction; got: {text}"
    );
    Ok(())
}

#[tokio::test]
async fn local_endpoint_second_turn_keeps_history_that_fits() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let client = ApiClient::new_mock(Arc::new(CaptureMessagesThenSuccessProducer {
        calls: Arc::clone(&calls),
        seen: Arc::clone(&seen),
    }));
    client.set_server_info(crate::api::client::ServerInfo {
        n_ctx: 8192,
        ..Default::default()
    });
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert(
        "nightly.yml".to_string(),
        "nightly workflow body".to_string(),
    );
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses);
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text(
                "read-only do not modify and debug [file: .github/workflows/release.yml]"
                    .to_string(),
            ),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("release summary".to_string()),
            cache_hint: None,
        },
    ];

    let result = manager
        .send_message(
            "read-only do not modify. next debug [file: .github/workflows/nightly.yml]".to_string(),
            None,
        )
        .await?;

    assert_eq!(result, "done");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 3, "history that fits is not touched");
    let texts: Vec<String> = seen.iter().map(|m| format!("{:?}", m.content)).collect();
    assert!(texts[0].contains("release.yml") && texts[1].contains("release summary"));
    assert!(texts[2].contains("nightly.yml") && !texts[2].contains("[conversation summary]"));
    Ok(())
}

#[tokio::test]
async fn local_second_turn_summary_omits_prior_tool_result_headers() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let client = ApiClient::new_mock(Arc::new(CaptureMessagesThenSuccessProducer {
        calls: Arc::clone(&calls),
        seen: Arc::clone(&seen),
    }));
    client.set_server_info(crate::api::client::ServerInfo {
        n_ctx: 8192,
        ..Default::default()
    });
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert(
        "nightly.yml".to_string(),
        "nightly workflow body".to_string(),
    );
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses)
        .with_compaction_config(always_compact());
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text(
                "read-only do not modify and debug [file: .github/workflows/release.yml]"
                    .to_string(),
            ),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("release summary".to_string()),
            cache_hint: None,
        },
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text(
                "tool_result read_file:\nname: release.yml\n(42 more lines)".to_string(),
            ),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("release tool result acknowledged".to_string()),
            cache_hint: None,
        },
    ];

    let result = manager
        .send_message(
            "read-only do not modify and debug [file: .github/workflows/nightly.yml]".to_string(),
            None,
        )
        .await?;

    assert_eq!(result, "done");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen.len(),
        1,
        "local handoff should compact to a single current-turn prompt"
    );
    let Content::Text(text) = &seen[0].content else {
        panic!("expected compacted current prompt as text message");
    };
    assert!(
        text.contains("read-only do not modify and debug [file: .github/workflows/release.yml]")
    );
    assert!(
        !text.contains("tool_result read_file"),
        "summary should carry prior user intent, not tool-result headers: {text}"
    );
    Ok(())
}

#[tokio::test]
async fn local_second_turn_summary_reuses_prior_current_request_line() -> Result<()> {
    let calls = Arc::new(std::sync::Mutex::new(0));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let client = ApiClient::new_mock(Arc::new(CaptureMessagesThenSuccessProducer {
        calls: Arc::clone(&calls),
        seen: Arc::clone(&seen),
    }));
    client.set_server_info(crate::api::client::ServerInfo {
        n_ctx: 8192,
        ..Default::default()
    });
    let mut mock_tool_responses = HashMap::new();
    mock_tool_responses.insert(
        "nightly.yml".to_string(),
        "nightly workflow body".to_string(),
    );
    let mut manager = ConversationManager::new_mock(client, mock_tool_responses)
        .with_compaction_config(always_compact());
    manager.api_messages = vec![
        ApiMessage {
            role: "user".to_string(),
            content: Content::Text(
                "[conversation summary] - user: read-only do not modify and debug [file: .github/workflows/release.yml]\n\nUse the summary only as background context. Treat the current request below as authoritative and do not continue earlier file targets unless the current request asks for them.\n\n[current request]\nread-only do not modify and debug [file: .github/workflows/nightly.yml]"
                    .to_string(),
            ),
            cache_hint: None,
        },
        ApiMessage {
            role: "assistant".to_string(),
            content: Content::Text("nightly summary".to_string()),
            cache_hint: None,
        },
    ];

    let result = manager
        .send_message(
            "read-only do not modify and debug [file: .github/workflows/version-bump.yml]"
                .to_string(),
            None,
        )
        .await?;

    assert_eq!(result, "done");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let Content::Text(text) = &seen[0].content else {
        panic!("expected compacted current prompt as text message");
    };
    assert!(
        text.contains(".github/workflows/nightly.yml"),
        "summary should carry the prior current request anchor: {text}"
    );
    assert!(
        !text.contains("- user: [conversation summary]"),
        "summary should not preserve prior summary scaffolding: {text}"
    );
    Ok(())
}
