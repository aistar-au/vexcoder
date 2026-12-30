use super::*;

async fn schema(version: u8) -> Value {
    let response = build_router(Config::default_for_tui())
        .oneshot(
            Request::get(format!("/v{version}/schema"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test]
async fn plan_11_approval_versioned_repository_contract() {
    let first = schema(1).await;
    let second = schema(2).await;
    let scope = json!({"task":"work","host":"github.com","account":"operator","repository":"team/project","operation":"repository_read"});
    let request = json!({"type":"approve_capability","task_id":"work","request_id":"review","capability":"network","scope":"once","repository_scope":scope});
    let frame = json!({"version":2,"task_id":"work","pulse":1,"seq":2,"frame_id":"evt:work:1:2","request_id":"review","source":"runtime","emitted_at":"2026-12-26T03:04:05Z","signal":{"type":"approval_request","tool_name":"repository_preflight","capability":"network","scope":"once","repository_scope":scope}});
    for (version, s) in [(1, &first), (2, &second)] {
        assert_eq!(s["version"], version);
        for kind in ["envelope", "request"] {
            assert_eq!(
                s[format!("{kind}_schema")]["$id"],
                format!("https://vexcoder.com/schemas/runtime_{kind}_v{version}.json")
            );
        }
        let req = jsonschema::validator_for(&s["request_schema"]).unwrap();
        let env = jsonschema::validator_for(&s["envelope_schema"]).unwrap();
        assert_eq!(req.is_valid(&request), version == 2);
        assert_eq!(env.is_valid(&frame), version == 2);
        if version == 1 {
            continue;
        }
        let mut denial = request.clone();
        denial["type"] = json!("deny_capability");
        denial.as_object_mut().unwrap().remove("scope");
        assert!(req.is_valid(&denial));
        denial.as_object_mut().unwrap().remove("repository_scope");
        assert!(!req.is_valid(&denial));
        for change in 0..6 {
            let mut bad = request.clone();
            match change {
                0 => {
                    bad.as_object_mut().unwrap().remove("repository_scope");
                }
                1 => bad["scope"] = json!("session"),
                2 => bad["repository_scope"]["server"] = json!("/local/path"),
                3 => bad["repository_scope"]["account"] = json!(""),
                4 => bad["repository_scope"]["repository"] = json!("team/.."),
                _ => bad["capability"] = json!("write-file"),
            }
            assert!(!req.is_valid(&bad), "{change}");
        }
        let mut missing = frame.clone();
        missing["signal"]
            .as_object_mut()
            .unwrap()
            .remove("repository_scope");
        assert!(!env.is_valid(&missing));
    }
}

#[tokio::test]
async fn plan_11_approval_v2_pulses_use_one_stream() {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let workspace = tempfile::tempdir().unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = workspace.path().into();
    config.model_url = format!("{url}/model");
    config.model_protocol = ModelProtocol::ChatCompat;
    let router=build_router(config).route("/model/v1/chat/completions",axum::routing::post(|| async {
        ([(CONTENT_TYPE, "text/event-stream")],
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"answer\"},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
    }));
    let handle = tokio::spawn(super::super::super::http::serve_plain_listener(
        listener,
        router,
        tokio_util::sync::CancellationToken::new(),
    ));
    let client = crate::net::http_client::default_client_builder(false)
        .no_proxy()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap();
    let schema = schema(2).await;
    let validator = jsonschema::validator_for(&schema["envelope_schema"]).unwrap();
    let res = client
        .post(format!("{url}/v2/pulses"))
        .json(&json!({"type":"submit_input","task_id":"sample","request_id":"r","input":"hello"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let text = res.text().await.unwrap();
    let frames: Vec<Value> = text
        .lines()
        .filter_map(|s| s.strip_prefix("data:"))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert!(!frames.is_empty());
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame["version"], 2);
        assert_eq!(frame["seq"], index + 1);
        assert!(validator.is_valid(frame), "{frame}");
    }
    assert_eq!(frames.last().unwrap()["signal"]["type"], "pulse_end");
    assert_eq!(frames.last().unwrap()["signal"]["status"], "completed");
    handle.abort();
}
