use super::*;
#[tokio::test]
async fn both_routes_send_the_same_first_request_with_restricted_tools() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut config = Config::default_for_tui();
        let workspace = tempfile::tempdir().unwrap();
        config.working_dir = workspace.path().into();
        config.model_url = format!("http://{}/model", listener.local_addr().unwrap());
        config.model_protocol = protocol;
        config.api_client.read_profile.context_tokens = Some(4096);
        config.api_client.read_profile.targeted = true;
        config.model_profile.max_tokens = 512;
        let route = match protocol {
            ModelProtocol::ChatCompat => "/model/v1/chat/completions",
            _ => "/model/v1/messages",
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let capture = move |body: axum::body::Bytes| {
            tx.send(body).unwrap();
            async { (StatusCode::BAD_REQUEST, "End of scripted request capture") }
        };
        let provider = axum::Router::new().route(route, axum::routing::post(capture));
        let server = spawn(async move { axum::serve(listener, provider).await.unwrap() });
        let policy = declared_rename(workspace.path());
        let router = build_router(config);
        let mut first = Vec::new();
        for (id, input) in [
            ("plain", "Rename a to b in a.rs."),
            ("edit", policy.as_str()),
        ] {
            let response = router
                .clone()
                .oneshot(request(
                    "/v1/pulses",
                    json!({"type":"submit_input","task_id":id,"request_id":id,"input":input}),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                to_bytes(response.into_body(), 1_000_000),
            )
            .await
            .unwrap()
            .unwrap();
            first.push(rx.try_recv().expect("first request"));
            assert!(rx.try_recv().is_err(), "unexpected additional request");
        }
        server.abort();
        let plain: Value = serde_json::from_slice(&first[0]).unwrap();
        let edit: Value = serde_json::from_slice(&first[1]).unwrap();
        assert_eq!(plain, edit, "first request differs for {protocol:?}");
        assert_eq!(first[0], first[1]);
        assert!(
            plain["tools"]
                .as_array()
                .is_some_and(|tools| !tools.is_empty())
        );
        let body = std::str::from_utf8(&first[1]).unwrap();
        assert!(body.contains("Rename a to b in a.rs."));
        for absent in ["[coding prompt:", "codebase_search", "[task]"] {
            assert!(!body.contains(absent), "unexpected {absent}");
        }
    }
}
