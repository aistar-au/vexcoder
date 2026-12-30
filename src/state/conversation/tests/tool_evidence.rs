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
