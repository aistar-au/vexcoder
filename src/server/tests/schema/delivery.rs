use super::*;
#[tokio::test]
async fn plan_10_delivery() {
    let mut config = Config::default_for_tui();
    config.model_url = "http://127.0.0.1:0".into();
    let state = LocalApiState::new(config);
    let request = Request::post("/v1/pulses")
        .header(CONTENT_TYPE, "application/json")
        .header("Last-Event-ID", "1:4")
        .body(Body::from(
            serde_json::to_vec(&RuntimeRequest::SubmitInput {
                request_id: "r1".into(),
                task_id: Some("resume".into()),
                input: "check".into(),
            })
            .unwrap(),
        ))
        .unwrap();
    let response = crate::server::http::build_router_with_state(state.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert!(
        std::str::from_utf8(&body)
            .unwrap()
            .contains("resume_unavailable")
    );
    assert!(state.tasks.lock().await.is_empty());
}

#[tokio::test]
async fn plan_10_delivery_sse_uses_the_accepted_position() {
    let (tx, rx) = crate::local_api::delivery::channel();
    let mut shared =
        crate::local_api::LocalApiTaskShared::new("delivered".into(), tx, Arc::default(), 1024);
    let first = shared
        .run
        .normalizer
        .start_pulse(1, Some("read".into()))
        .unwrap();
    drop(shared);
    let response = crate::server::sse::runtime_sse_response(rx, std::time::Duration::from_secs(15))
        .into_response();
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.lines().any(|s| s == "id: 1:1"));
    assert!(text.contains(&serde_json::to_string(&first).unwrap()));
}
