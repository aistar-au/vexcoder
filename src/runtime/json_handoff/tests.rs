use super::*;
use serde_json::json;

#[test]
fn runtime_envelope_serializes_with_required_fields() {
    let envelope = RuntimeEnvelope {
        call_origin: None,
        recovery: None,
        version: 1,
        task_id: "task-1741700000000".to_string(),
        pulse: 1,
        seq: 3,
        frame_id: "evt:task-1741700000000:1:3".to_string(),
        emitted_at: "2026-04-16T00:00:00.000Z".to_string(),
        source: RuntimeEnvelopeSource::Model,
        request_id: Some("req-1".to_string()),
        parent_frame_id: None,
        signal: RuntimeSignal::ToolCallStarted {
            tool_call_id: "tx_1_9a2f".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "src/app.rs"}),
            status: crate::state::ToolStatus::Pending,
            started_at: "2026-04-16T00:00:00.000Z".to_string(),
        },
    };
    let v = serde_json::to_value(&envelope).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(v["source"], "model");
    assert_eq!(v["signal"]["type"], "tool_call_started");
    assert_eq!(v["signal"]["tool_name"], "read_file");
}

#[test]
fn schema_assets_parse_as_json_with_correct_ids() {
    let envelope_schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schemas/runtime_envelope_v1.json")).unwrap();
    let request_schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schemas/runtime_request_v1.json")).unwrap();
    assert_eq!(
        envelope_schema["$id"],
        "https://vexcoder.com/schemas/runtime_envelope_v1.json"
    );
    assert_eq!(
        request_schema["$id"],
        "https://vexcoder.com/schemas/runtime_request_v1.json"
    );
    assert_eq!(envelope_schema["properties"]["version"]["const"], 1);
}

#[test]
fn grammar_asset_contains_required_tool_rules() {
    let grammar = include_str!("../../../grammars/tool_call.gbnf");
    assert!(grammar.contains("tool_call ::= \"{\""));
    assert!(grammar.contains("mcp_tool ::= \"\\\"mcp."));
    assert!(grammar.contains("\\\"read_file\\\""));
}

#[test]
fn normalizer_discards_provider_ids_and_tracks_tool_results() {
    let mut normalizer = RuntimeEnvelopeNormalizer::new("task-1");
    let _ = normalizer.start_pulse(1, Some("ship it".to_string()));

    let tool_call = normalizer
        .normalize_content_block(&ContentBlock::ToolUse {
            id: "provider-call-1".to_string(),
            name: "write_file".to_string(),
            input: json!({"path": "src/main.rs"}),
            metadata: None,
        })
        .unwrap()
        .pop()
        .expect("tool call envelope");

    let runtime_call_id = match &tool_call.signal {
        RuntimeSignal::ToolCallStarted {
            tool_call_id,
            tool_name,
            arguments,
            ..
        } => {
            assert_ne!(
                tool_call_id, "provider-call-1",
                "provider ID must be replaced"
            );
            assert_eq!(tool_name, "write_file");
            assert_eq!(arguments["path"], "src/main.rs");
            tool_call_id.clone()
        }
        other => panic!("expected ToolCallStarted, got {other:?}"),
    };

    let tool_result = normalizer
        .normalize_content_block(&ContentBlock::ToolResult {
            tool_use_id: "provider-call-1".to_string(),
            content: "ok".to_string(),
            is_error: false,
        })
        .unwrap()
        .pop()
        .expect("tool result envelope");

    match tool_result.signal {
        RuntimeSignal::ToolCallCompleted {
            tool_call_id,
            status,
            output,
            ..
        } => {
            assert_eq!(
                tool_call_id, runtime_call_id,
                "result must reference runtime ID"
            );
            assert_eq!(status, crate::state::ToolStatus::Complete);
            assert_eq!(output, "ok");
        }
        other => panic!("expected ToolCallCompleted, got {other:?}"),
    }
}

#[test]
fn invalid_pulse_and_result_leave_the_last_committed_call_intact() {
    let mut w = RuntimeEnvelopeNormalizer::new_with_delta_accumulator(
        "task",
        Arc::new(DeltaAccumulator::new(1 << 20)),
    );
    w.start_pulse(1, None).unwrap();
    let start = w
        .record_tool_call(
            "id".into(),
            "write_file".into(),
            json!({"path":"a.rs","content":"ok"}),
        )
        .unwrap();
    let seq = w.next_seq;
    assert_eq!(w.start_pulse(2, None), Err(OrderError::Correlation));
    assert_eq!(
        w.record_tool_result(
            super::ResultReference::Runtime("id"),
            "x".repeat(1 << 18),
            false,
            None
        ),
        Err(OrderError::InvalidFrame)
    );
    assert_eq!(
        w.record_tool_result(
            super::ResultReference::Runtime("other"),
            "ok".into(),
            false,
            None
        ),
        Err(OrderError::Correlation)
    );
    assert_eq!((w.pulse, w.next_seq), (1, seq));
    assert!(w.turn_changed_files.is_empty());
    assert_eq!(w.pending_tool_calls.len(), 1);
    let result = w
        .record_tool_result(
            super::ResultReference::Runtime("id"),
            "ok".into(),
            false,
            None,
        )
        .unwrap();
    assert_eq!(result.seq, seq);
    assert_eq!(result.parent_frame_id, Some(start.frame_id));
    assert_eq!(
        w.record_tool_result(
            super::ResultReference::Runtime("id"),
            "again".into(),
            false,
            None
        ),
        Err(OrderError::Correlation)
    );
    w.emit_cancelled(Default::default()).unwrap();
    assert_eq!(w.start_pulse(2, None).unwrap().seq, 1);
}

#[test]
fn writer_keeps_the_last_two_positions_for_failure_and_end() {
    let mut w = RuntimeEnvelopeNormalizer::new("order");
    w.start_pulse(1, None).unwrap();
    w.next_seq = u64::MAX - 2;
    assert_eq!(
        w.normalize_ui_update(&UiUpdate::StreamDelta("a".into()), None),
        Err(OrderError::Exhausted)
    );
    assert_eq!(
        w.record_tool_call("a".into(), "read_file".into(), json!({})),
        Err(OrderError::Exhausted)
    );
    assert!(w.block_sources.is_empty() && w.pending_tool_calls.is_empty());
    assert_eq!(w.tool_id_counter.load(Ordering::SeqCst), 0);
    let end = w
        .emit_error(
            "runtime_error".into(),
            "capacity".into(),
            false,
            Default::default(),
        )
        .unwrap();
    assert_eq!(
        end.iter().map(|e| e.seq).collect::<Vec<_>>(),
        [u64::MAX - 2, u64::MAX - 1]
    );
    assert_eq!(
        w.next_envelope(RuntimeSignal::TranscriptLine { line: "x".into() }),
        Err(OrderError::Exhausted)
    );
}

#[test]
fn same_name_approvals_follow_the_bound_id_even_in_reverse_order() {
    let mut w = RuntimeEnvelopeNormalizer::new_with_delta_accumulator(
        "task",
        Arc::new(DeltaAccumulator::new(1 << 20)),
    );
    w.start_pulse(1, None).unwrap();
    let start = |w: &mut RuntimeEnvelopeNormalizer, id: &str| {
        w.record_tool_call(
            id.into(),
            "write_file".into(),
            json!({"path":id,"content":"ok"}),
        )
        .unwrap()
        .frame_id
    };
    let first = start(&mut w, "first");
    let second = start(&mut w, "second");
    let signal = || RuntimeSignal::ApprovalRequest {
        tool_name: Some("write_file".into()),
        capability: "write-file".into(),
        scope: "once".into(),
        review: None,
    };
    assert_eq!(
        w.approval(signal(), "r".into(), Some("missing")),
        Err(OrderError::Correlation)
    );
    assert_eq!(
        w.approval(signal(), "r2".into(), Some("second"))
            .unwrap()
            .parent_frame_id,
        Some(second)
    );
    assert_eq!(
        w.approval(signal(), "r1".into(), Some("first"))
            .unwrap()
            .parent_frame_id,
        Some(first)
    );
}

#[test]
fn final_tool_id_is_issued_once_without_wrapping() {
    let counter = AtomicU32::new(u32::MAX - 1);
    let issue = || generate_tool_call_id(&counter, 0xab);
    let results = std::thread::scope(|scope| {
        let other = scope.spawn(issue);
        [issue(), other.join().unwrap()]
    });
    assert!(results.contains(&Ok("tx_4294967295_00ab".to_owned())));
    assert!(results.contains(&Err(OrderError::Exhausted)));
    assert_eq!(issue(), Err(OrderError::Exhausted));
    assert_eq!(counter.load(Ordering::SeqCst), u32::MAX);
}
