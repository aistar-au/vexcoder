use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use axum::response::IntoResponse;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tower::ServiceExt;

use crate::config::Config;
use crate::http_facade::{Request, StatusCode};
use crate::local_api::{LocalApiMode, LocalApiTaskShared};
use crate::runtime::json_handoff::{RuntimeEnvelopeNormalizer, RuntimeSignal};

use super::build_router;
use crate::server::sse::runtime_sse_response;

mod fixtures;

#[tokio::test]
async fn capture_tool_evidence_contract_sse() {
    let router = build_router(Config::default_for_tui());
    let response = router
        .oneshot(
            Request::get("/v1/schema")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let bundle: Value = serde_json::from_slice(&body).unwrap();
    let schema = &bundle["envelope_schema"];
    assert!(schema.is_object(), "missing served envelope schema");

    let mut normalizer = RuntimeEnvelopeNormalizer::new("contract-task");
    let mut envelopes = vec![normalizer.start_pulse(1, Some("fixture input".into()))];
    envelopes.extend(fixtures::signals().into_iter().map(|sample| {
        let signal: RuntimeSignal = serde_json::from_value(sample.clone())
            .unwrap_or_else(|error| panic!("invalid runtime fixture {}: {error}", sample["type"]));
        normalizer.emit_signal(signal)
    }));
    let (tx, rx) = mpsc::unbounded_channel();
    let mut shared = LocalApiTaskShared::new(
        "contract-task".into(),
        tx,
        Arc::new(AtomicBool::new(false)),
        1024 * 1024,
    );
    LocalApiMode::emit_envelopes(&mut shared, envelopes.clone());
    drop(shared);
    let response = runtime_sse_response(rx, Duration::from_secs(30)).into_response();
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let frames: Vec<Value> = std::str::from_utf8(&body)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect();

    assert_eq!(frames.len(), envelopes.len(), "SSE lost a fixture frame");
    for (index, (frame, envelope)) in frames.iter().zip(&envelopes).enumerate() {
        assert_eq!(*frame, serde_json::to_value(envelope).unwrap());
        assert_eq!(frame["task_id"], "contract-task");
        assert_eq!(frame["seq"], index + 1);
    }
    if let Some(path) = std::env::var_os("VEX_TOOL_EVIDENCE_CAPTURE") {
        let capture = json!({"schema": schema, "frames": frames});
        std::fs::write(path, serde_json::to_vec_pretty(&capture).unwrap()).unwrap();
    }
}
