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
