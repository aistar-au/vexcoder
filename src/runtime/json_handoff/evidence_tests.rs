use super::*;
use crate::api::stream::provider::ProviderStreamItem;
use serde_json::json;

#[test]
fn evidence_web_search_correlates_citations() {
    let mut n = RuntimeEnvelopeNormalizer::new("task");
    n.start_pulse(1, None).unwrap();
    n.normalize_content_block(&ContentBlock::ServerToolUse {
        id: "server-123".into(),
        name: "web_search".into(),
        input: json!({}),
    })
    .unwrap();
    let out = n.normalize_content_block(&ContentBlock::WebSearchToolResult {
        tool_use_id: "server-123".into(),
        content: json!([{"id":"cite-123","type":"web_search_result","url":"https://example.org"}]),
    }).unwrap();
    assert_eq!(out.len(), 1);
    let wire = serde_json::to_string(&out).unwrap();
    assert!(wire.contains("cite-123") && wire.contains("server-123"));
}

#[test]
fn evidence_streamed_server_result_is_preserved() {
    let mut n = RuntimeEnvelopeNormalizer::new("task");
    n.start_pulse(1, None).unwrap();
    let out = n.normalize_provider_stream_item(ProviderStreamItem::ContentBlockStart {
        index: 1,
        content_block: json!({"type":"tool_result","tool_use_id":"server-123","content":"fixture"}),
    }).unwrap();
    assert_eq!(
        out.iter()
            .filter(|event| matches!(&event.signal, RuntimeSignal::ToolCallCompleted { .. }))
            .count(),
        1
    );
    assert!(serde_json::to_string(&out).unwrap().contains("server-123"));
}

#[test]
fn server_result_does_not_consume_pending_local_call() {
    let mut n = RuntimeEnvelopeNormalizer::new("task");
    n.start_pulse(1, None).unwrap();
    let call = n
        .normalize_content_block(&ContentBlock::ToolUse {
            id: "shared-id".into(),
            name: "read_file".into(),
            input: json!({}),
            metadata: None,
        })
        .unwrap()
        .pop()
        .unwrap();
    let RuntimeSignal::ToolCallStarted { tool_call_id, .. } = call.signal else {
        panic!("missing local start")
    };
    assert!(
        n.normalize_content_block(&ContentBlock::ServerToolUse {
            id: "shared-id".into(),
            name: "remote_read".into(),
            input: json!({}),
        })
        .unwrap()
        .is_empty()
    );
    let remote = n
        .normalize_content_block(&ContentBlock::ToolResult {
            tool_use_id: "shared-id".into(),
            content: "remote".into(),
            is_error: false,
        })
        .unwrap()
        .pop()
        .unwrap();
    assert!(
        matches!(remote.signal, RuntimeSignal::ToolCallCompleted{tool_call_id: ref id,..} if id != &tool_call_id),
        "server result claimed the local call"
    );
    let local = n
        .normalize_stream_block(&StreamBlock::ToolResult {
            tool_call_id: "shared-id".into(),
            output: "local".into(),
            is_error: false,
            evidence: None,
        })
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(local.parent_frame_id, Some(call.frame_id));
    assert!(
        matches!(local.signal, RuntimeSignal::ToolCallCompleted{tool_call_id:id,..} if id == tool_call_id)
    );
}

#[test]
fn reused_provider_id_stays_with_its_task_and_pulse() {
    for task in ["one", "two"] {
        let mut n = RuntimeEnvelopeNormalizer::new(task);
        for pulse in 1..=2 {
            n.start_pulse(pulse, None).unwrap();
            let key = "tx_1_0001";
            let result = StreamBlock::ToolResult {
                tool_call_id: key.into(),
                output: "local".into(),
                is_error: false,
                evidence: None,
            };
            assert!(matches!(
                n.normalize_stream_block(&result),
                Err(OrderError::Correlation)
            ));
            let start = n
                .normalize_stream_block(&StreamBlock::ToolCall {
                    id: key.into(),
                    name: "read_file".into(),
                    input: json!({"path":"src/a.rs"}),
                    status: ToolStatus::Pending,
                })
                .unwrap()
                .pop()
                .unwrap();
            let remote = n
                .normalize_content_block(&ContentBlock::WebSearchToolResult {
                    tool_use_id: key.into(),
                    content: json!([]),
                })
                .unwrap()
                .pop()
                .unwrap();
            assert_eq!(remote.task_id, task);
            assert!(remote.parent_frame_id.is_none());
            let end = n.normalize_stream_block(&result).unwrap().pop().unwrap();
            assert_eq!(end.parent_frame_id, Some(start.frame_id));
            assert_eq!(end.task_id, task);
            assert!(matches!(
                n.normalize_stream_block(&result),
                Err(OrderError::Correlation)
            ));
        }
    }
}
