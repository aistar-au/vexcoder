use super::super::*;
use crate::app::ModelProtocol;
use futures::StreamExt;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Decision {
    Allow,
    Deny,
    Cancel,
    Expire,
}

fn post(path: &str, value: Value) -> Request<Body> {
    Request::post(path)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(value.to_string()))
        .unwrap()
}

#[tokio::test]
async fn plan_11_approval() {
    use Decision::*;
    for version in [1, 2] {
        for decision in [Allow, Deny, Cancel, Expire] {
            counted(version, decision).await;
        }
    }
}

// One entry per dispatch makes repeated effects visible, even for identical calls.
async fn counted(version: u8, decision: Decision) {
    use Decision::*;
    let root = tempfile::tempdir().unwrap();
    let count = root.path().join("count");
    #[cfg(windows)]
    let args = json!({"command":"cmd","args":["/D","/C","echo x>>count"]});
    #[cfg(not(windows))]
    let args = json!({"command":"sh","args":["-c","printf x >> count"]});
    let call = json!({"index":0,"id":"count_one","type":"function","function":{"name":"run_command","arguments":args.to_string()}});
    let first = json!({"choices":[{"index":0,"delta":{"tool_calls":[call]},"finish_reason":null}]});
    let end = json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
    let stop = json!({"choices":[{"index":0,"delta":{"content":"end"},"finish_reason":"stop"}]});
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = root.path().into();
    config.model_url = format!("http://{}/model", listener.local_addr().unwrap());
    config.model_protocol = ModelProtocol::ChatCompat;
    let sent = Arc::new(AtomicBool::new(false));
    let model = move |axum::Json(_): axum::Json<Value>| {
        let text = if sent.swap(true, std::sync::atomic::Ordering::SeqCst) {
            format!("data: {stop}\n\ndata: [DONE]\n\n")
        } else {
            format!("data: {first}\n\ndata: {end}\n\ndata: [DONE]\n\n")
        };
        async move { ([(CONTENT_TYPE, "text/event-stream")], text) }
    };
    let mock = axum::Router::new().route("/model/v1/chat/completions", axum::routing::post(model));
    let server = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let router = build_router(config);
    let approve = format!("/v{version}/approve");
    let req = post(
        &format!("/v{version}/pulses"),
        json!({"type":"submit_input","input":"Run the command to write one entry in count","request_id":"submit","task_id":"sample"}),
    );
    let response = router.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body().into_data_stream();

    let mut asked = 0;
    let mut resolved = vec![];
    let mut ended = false;
    while let Some(bytes) = tokio::time::timeout(std::time::Duration::from_secs(10), body.next())
        .await
        .unwrap()
    {
        // The in-process router yields whole SSE events before HTTP framing.
        let bytes = bytes.unwrap();
        for data in std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
        {
            let event: Value = serde_json::from_str(data).unwrap();
            if version == 1 {
                crate::wire::validate(&event).unwrap();
            } else {
                assert!(crate::wire::scoped::VALID_ENVELOPE.is_valid(&event));
            }
            assert_eq!(event["version"], version);
            let signal = &event["signal"];

            match signal["type"].as_str().unwrap() {
                "approval_request" => {
                    asked += 1;
                    assert_eq!(asked, 1);
                    assert_eq!(signal["capability"], "run-command");
                    let mut reply = json!({"type":"approve_capability","task_id":"sample","request_id":event["request_id"],"scope":"once","capability":"run-command"});
                    let mut wrong = reply.clone();
                    wrong["capability"] = json!("write-file");
                    assert_eq!(
                        router
                            .clone()
                            .oneshot(post(&approve, wrong))
                            .await
                            .unwrap()
                            .status(),
                        StatusCode::CONFLICT
                    );
                    assert!(!count.exists());
                    match decision {
                        Allow => {}
                        Deny => {
                            reply["type"] = json!("deny_capability");
                            reply.as_object_mut().unwrap().remove("scope");
                        }
                        Cancel => {
                            let interrupt = post(
                                "/v1/interrupt",
                                json!({"type":"interrupt","task_id":"sample","request_id":"stop"}),
                            );
                            assert_eq!(
                                router.clone().oneshot(interrupt).await.unwrap().status(),
                                StatusCode::OK
                            );
                        }
                        Expire => {
                            tokio::time::pause();
                            tokio::time::advance(std::time::Duration::from_secs(601)).await;
                            let status = router
                                .clone()
                                .oneshot(post(&approve, reply.clone()))
                                .await
                                .unwrap()
                                .status();
                            tokio::time::resume();
                            assert!(matches!(
                                status,
                                StatusCode::CONFLICT | StatusCode::NOT_FOUND
                            ));
                            continue;
                        }
                    }
                    let status = router
                        .clone()
                        .oneshot(post(&approve, reply.clone()))
                        .await
                        .unwrap()
                        .status();
                    if decision == Cancel {
                        assert!(matches!(
                            status,
                            StatusCode::CONFLICT | StatusCode::NOT_FOUND
                        ));
                    } else {
                        assert_eq!(status, StatusCode::OK);
                    }
                    let repeated = router
                        .clone()
                        .oneshot(post(&approve, reply))
                        .await
                        .unwrap()
                        .status();
                    assert!(matches!(
                        repeated,
                        StatusCode::CONFLICT | StatusCode::NOT_FOUND
                    ));
                }
                "approval_resolved" => resolved.push(signal["approved"].as_bool().unwrap()),
                "pulse_end" => ended = true,
                _ => {}
            }
        }
    }

    server.abort();
    assert!(ended, "{decision:?}");
    assert_eq!(asked, 1);
    match decision {
        Allow => {
            assert_eq!(resolved, [true]);
            assert_eq!(std::fs::read_to_string(&count).unwrap().trim(), "x");
        }
        Deny => assert_eq!(resolved, [false]),
        Cancel | Expire => assert!(resolved.is_empty()),
    }
    if decision != Allow {
        assert!(!count.exists(), "{decision:?}");
    }
}
