use super::*;
use crate::api::stream::provider::ProviderStreamItem;
use serde_json::json;

#[test]
fn evidence_web_search_correlates_citations() {
    let mut n = RuntimeEnvelopeNormalizer::new("task");
    n.start_pulse(1, None);
    let mut block = |index, content_block| {
        n.normalize_provider_stream_item(ProviderStreamItem::ContentBlockStart {
            index,
            content_block,
        })
    };
    let start = json!({"type":"server_tool_use","id":"server-123","name":"web_search","input":{}});
    let shown = block(0, start);
    let is_call =
        |item: &RuntimeEnvelope| matches!(item.signal, RuntimeSignal::ToolCallStarted { .. });
    assert!(!shown.iter().any(is_call), "the server runs it");
    let out = block(
        1,
        json!({"type":"web_search_tool_result","tool_use_id":"server-123","content":[
            {"id":"cite-123","type":"web_search_result","url":"https://example.org"}
        ]}),
    );
    assert_eq!(out.len(), 1);
    let wire = serde_json::to_string(&out).unwrap();
    assert!(wire.contains("cite-123") && wire.contains("server-123"));
}

#[test]
fn evidence_streamed_server_result_is_preserved() {
    let mut n = RuntimeEnvelopeNormalizer::new("task");
    n.start_pulse(1, None);
    let out = n.normalize_provider_stream_item(ProviderStreamItem::ContentBlockStart {
        index: 1,
        content_block: json!({"type":"tool_result","tool_use_id":"server-123","content":"fixture"}),
    });
    assert_eq!(
        out.iter()
            .filter(|event| matches!(&event.signal, RuntimeSignal::ToolCallCompleted { .. }))
            .count(),
        1
    );
    assert!(serde_json::to_string(&out).unwrap().contains("server-123"));
}
