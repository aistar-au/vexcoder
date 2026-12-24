use super::*;

#[tokio::test]
async fn empty_and_null_content_fallback_emit_pulse_end_without_tool_calls() {
    for (label, content_field) in [("empty-string", json!("")), ("null-no-tools", json!(null))] {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let response = json!({"id":"chatcmpl-edge","object":"chat.completion","created":1,"model":"test-model","choices":[{"index":0,"message":{"role":"assistant","content": content_field},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":1,"total_tokens":6}});
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route(
                    "/v1/chat/completions",
                    post(move |Json(p): Json<Value>| {
                        let resp = response.clone();
                        async move {
                            if stream_requested(&p) {
                                no_initial_sse_response()
                            } else {
                                Json(resp).into_response()
                            }
                        }
                    }),
                ),
            )
            .await
            .unwrap();
        });
        let config = build_chat_compat_config(&format!("http://{addr}"), "edge-model");
        let client = vexcoder::api::ApiClient::new(&config).expect("client");
        let mut stream = client
            .create_stream(&single_user_message("Say nothing."))
            .await
            .expect("must not error");
        let envelopes: Vec<_> = {
            let mut v = Vec::new();
            while let Some(e) = stream.next().await {
                v.push(e.expect("envelope"));
            }
            v
        };
        assert!(
            envelopes
                .iter()
                .any(|e| matches!(&e.signal, RuntimeSignal::PulseEnd { .. })),
            "{label}: must emit PulseEnd"
        );
        assert!(
            !envelopes
                .iter()
                .any(|e| matches!(&e.signal, RuntimeSignal::ToolCallStarted { .. })),
            "{label}: must not emit ToolCallStarted"
        );
        server.abort();
    }
}
