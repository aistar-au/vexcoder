use super::*;

#[test]
fn tool_result_signal_uses_recorded_start_time() {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );
    let started_at = "2026-04-16T00:00:00.000Z"
        .parse::<crate::runtime::timestamp::UtcTimestamp>()
        .unwrap();
    manager.record_tool_call_started_at("toolu_01", started_at);
    let signal = manager.tool_result_signal(
        "toolu_01",
        Some("read_file".to_string()),
        "ok".to_string(),
        false,
        "2026-04-16T00:00:00.250Z".parse().unwrap(),
        None,
    );
    match signal {
        crate::runtime::json_handoff::RuntimeSignal::ToolCallCompleted {
            started_at,
            duration_ms,
            ..
        } => {
            assert_eq!(started_at.as_deref(), Some("2026-04-16T00:00:00.000Z"));
            assert_eq!(duration_ms, Some(250));
        }
        other => panic!("expected ToolCallCompleted, got {other:?}"),
    }
}

#[tokio::test]
async fn plan_02_single_result() {
    use crate::runtime::task_document::PulseEntry;
    use crate::state::StreamBlock;

    for failed in [false, true] {
        let mut reply = plain_text_round("provider", "ok");
        let result = json!({"type":"content_block_start","index":1,"content_block":{
            "type":"tool_result","tool_use_id":"remote-1","content":"fixture","is_error":failed
        }});
        reply.insert(1, format!("event: content_block_start\ndata: {result}"));
        reply.insert(
            2,
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}".into(),
        );
        let mock = Arc::new(MockApiClient::new(vec![reply]));
        let mut manager = ConversationManager::new_mock(
            ApiClient::new_mock(mock.clone()).with_structured_tool_protocol(),
            HashMap::new(),
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        manager
            .send_message("read".into(), Some(&tx))
            .await
            .unwrap();
        let entries = &manager.task_doc().unwrap().completed_turns[0].entries;
        assert_eq!(
            entries
                .iter()
                .filter(|e| matches!(e,PulseEntry::ToolResult{is_error,..} if *is_error==failed))
                .count(),
            1,
            "{entries:?}"
        );
        assert!(
            !entries
                .iter()
                .any(|e| matches!(e, PulseEntry::ToolCall { .. }))
        );
        let mut posted = 0;
        while let Ok(update) = rx.try_recv() {
            if let ConversationStreamUpdate::BlockStart {
                block: StreamBlock::ToolResult { is_error, .. },
                ..
            } = update
            {
                assert_eq!(is_error, failed);
                posted += 1;
            }
        }
        assert_eq!(posted, 1);
        assert_eq!(mock.remaining(), 0);
    }
}

// Native dispatch on 38c697a0, task-edit/1/tx_2_0001.
#[tokio::test]
async fn plan_12_cleanup_journal_excludes_another_writer_until_the_turn_ends() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path();
    let mut owner = super::tool_execution::effect_session(root);
    let other = super::tool_execution::effect_session(root);
    let write =
        |id: &str, text: &str| checked_read(id, "write_file", json!({"path":id,"content":text}));
    let limit = Duration::from_secs(5);
    for text in ["one", "two"] {
        owner
            .execute_with_evidence(&mut Default::default(), &write(text, text)?, limit, None)
            .await?;
    }
    let error = other
        .execute_with_evidence(
            &mut Default::default(),
            &write("other", "wrong")?,
            limit,
            None,
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("journal is in use"), "{error:#}");
    assert!(!root.join("other").exists());
    for file in ["one", "two"] {
        assert_eq!(std::fs::read_to_string(root.join(file))?, file);
    }
    owner.finish_turn_doc(crate::runtime::PulseOutcome::Completed, Default::default());
    owner.begin_turn_doc("Write the third file".into(), PulseToolPolicy::Default);
    owner
        .execute_with_evidence(
            &mut Default::default(),
            &write("three", "three")?,
            limit,
            None,
        )
        .await?;
    owner.finish_turn_doc(crate::runtime::PulseOutcome::Completed, Default::default());
    assert_eq!(std::fs::read_to_string(root.join("three"))?, "three");
    let path = crate::runtime::TaskState::state_dir_from(root).join("receipt.run/effects");
    let data = std::fs::read_to_string(path)?;
    let rows = data
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[0], json!({"open":1}));
    assert_eq!(rows[5], json!({"open":2}));
    for (i, id) in [(1, "one"), (3, "two"), (6, "three")] {
        assert_eq!(rows[i]["call"], id);
        assert_eq!(rows[i]["state"], "dispatched");
        assert_eq!(rows[i + 1]["call"], id);
        assert_eq!(rows[i + 1]["state"], "succeeded");
    }
    Ok(())
}
