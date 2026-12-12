use super::*;
use crate::api::stream::StreamParser;
use crate::app::runtime_tokio::sync::mpsc;
use crate::local_api::{LocalApiMode, LocalApiTaskShared};
use crate::runtime::json_handoff::RuntimeSignal;
use axum::response::IntoResponse;
use serde_json::json;

#[tokio::test]
async fn provider_evidence_round_trips_through_local_sse() {
    let mut parser = StreamParser::new();
    let id = "tx_provider_only";
    let hits = json!([{"id":"cite-b","url":"https://example.org/b"},
                      {"id":"cite-a","url":"https://example.org/a"}]);
    let mut events = Vec::new();
    for (index, block) in [
        json!({"type":"server_tool_use","id":id,"name":"web_search","input":{}}),
        json!({"type":"web_search_tool_result","tool_use_id":id,"content":hits}),
    ]
    .into_iter()
    .enumerate()
    {
        for frame in [
            json!({"type":"content_block_start","index":index,"content_block":block}),
            json!({"type":"content_block_stop","index":index}),
        ] {
            events.extend(
                parser
                    .process(format!("data: {frame}\n\n").as_bytes())
                    .unwrap(),
            );
        }
    }
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
    let results: Vec<_> = events
        .iter()
        .filter(|e| matches!(e.signal, RuntimeSignal::ToolCallCompleted { .. }))
        .collect();
    assert_eq!(results.len(), 1);
    let value = serde_json::to_value(results[0]).unwrap();
    let evidence = &value["signal"]["evidence"];
    assert_eq!(evidence["provider_id"], id);
    assert_eq!(evidence["source"], "web_search");
    assert_eq!(evidence["annotations"]["server_tool"], "web_search");
    assert_eq!(evidence["citations"], hits);
    assert_ne!(
        value["signal"]["tool_call_id"], id,
        "provider IDs are not runtime IDs"
    );

    let (tx, rx) = mpsc::unbounded_channel();
    let mut task = LocalApiTaskShared::new(events[0].task_id.clone(), tx, Arc::default(), 1024);
    LocalApiMode::emit_envelopes(&mut task, events.clone());
    drop(task);
    let sse = super::super::sse::runtime_sse_response(rx, std::time::Duration::from_secs(15))
        .into_response();
    let wire = to_bytes(sse.into_body(), 1 << 20).await.unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = workspace.path().into();
    let response = build_router(config)
        .oneshot(Request::get("/v1/schema").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bundle: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1 << 20).await.unwrap()).unwrap();
    let schema = jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&bundle["envelope_schema"])
        .unwrap();
    let frames = super::schema::decode_sse(std::str::from_utf8(&wire).unwrap());
    assert_eq!(json!(frames), json!(events));
    for frame in &frames {
        schema.validate(frame).unwrap();
    }
    let mut consumer = StreamParser::new();
    let mut received = Vec::new();
    for chunk in wire.chunks(11) {
        received.extend(consumer.process(chunk).unwrap());
    }
    assert_eq!(
        received, events,
        "all task, pulse, frame and evidence fields"
    );
    let mut malformed = value;
    malformed["signal"]["tool_call_id"] = json!(id);
    assert!(!schema.is_valid(&malformed));
    let rejected = StreamParser::new()
        .process_sse_frame("", &malformed.to_string())
        .unwrap();
    assert!(
        matches!(rejected.as_slice(), [e] if matches!(&e.signal, RuntimeSignal::Error {code,..} if code=="invalid_runtime_envelope"))
    );
}
