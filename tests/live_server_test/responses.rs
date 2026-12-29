#[tokio::test]
async fn test_live_server_model_listing() {
    let base_url = live_server_url();
    let model = require_live_server!(&base_url);
    assert!(
        !model.is_empty(),
        "model listing must return at least one model name"
    );
}

#[tokio::test]
async fn messages_v1_stream_emits_text_and_completes() {
    let (base_url, server) = spawn_messages_v1_stream_server().await;
    let config = build_messages_v1_config(&base_url, "stream-test-model");

    let client = vexcoder::api::ApiClient::new(&config).expect("client should build");
    let mut stream = client
        .create_stream(&single_user_message(
            "Reply with a short plain-text acknowledgement.",
        ))
        .await
        .expect("messages-v1 stream should start");

    let mut transcript = String::new();
    let mut completed = false;

    while let Some(envelope) = stream.next().await {
        let envelope = envelope.expect("messages-v1 envelope");
        match envelope.signal {
            RuntimeSignal::TranscriptBlockDelta { delta, .. } => transcript.push_str(&delta),
            RuntimeSignal::TranscriptBlockStart {
                block: vexcoder::state::StreamBlock::FinalText { content },
                ..
            } => transcript.push_str(&content),
            RuntimeSignal::PulseEnd { status, .. } if status == "completed" => completed = true,
            _ => {}
        }
    }

    assert!(completed, "messages-v1 stream must complete successfully");
    assert!(
        !transcript.trim().is_empty(),
        "messages-v1 stream must emit assistant text"
    );
    server.abort();
}

#[tokio::test]
async fn stalled_stream_falls_back_to_non_stream_json_for_both_protocols() {
    for protocol in ["chat-compat", "messages-v1"] {
        let (base_url, server) = spawn_stalled_server().await;
        let config = if protocol == "chat-compat" {
            build_chat_compat_config(&base_url, "stalled-test-model")
        } else {
            build_messages_v1_config(&base_url, "stalled-test-model")
        };
        let client = vexcoder::api::ApiClient::new(&config).expect("client should build");
        let started = Instant::now();
        let mut stream = client
            .create_stream(&single_user_message("Inspect src/lib.rs."))
            .await
            .expect("stalled stream should fall back");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{protocol}: fallback should be prompt; elapsed={:?}",
            started.elapsed()
        );

        let envelopes: Vec<_> = {
            let mut v = Vec::new();
            while let Some(e) = stream.next().await {
                v.push(e.expect("envelope"));
            }
            v
        };
        let expected_id = if protocol == "chat-compat" {
            "call_stalled_1"
        } else {
            "toolu_stalled_1"
        };
        assert!(envelopes.iter().any(|e| matches!(&e.signal, RuntimeSignal::TranscriptBlockStart { block: vexcoder::state::StreamBlock::ToolCall { id, name, .. }, .. } if id == expected_id && name == "read_file")), "{protocol}: must emit tool call block");
        assert!(envelopes.iter().any(|e| matches!(&e.signal, RuntimeSignal::ToolCallStarted { tool_call_id, tool_name, .. } if tool_call_id.starts_with("tx_") && tool_name == "read_file")), "{protocol}: must emit ToolCallStarted");
        assert!(
            !envelopes
                .iter()
                .any(|e| matches!(&e.signal, RuntimeSignal::ToolCallArgumentsDelta { .. })),
            "{protocol}: materialized fallback must not emit deltas"
        );
        assert!(envelopes.iter().any(|e| matches!(&e.signal, RuntimeSignal::PulseEnd { status, .. } if status == "completed")), "{protocol}: must emit PulseEnd");
        server.abort();
    }
}

#[tokio::test]
async fn batch_auto_detects_protocol_and_produces_correct_output_for_text_and_jsonl() {
    for (label, jsonl) in [
        ("chat-compat text", false),
        ("messages-v1 text", false),
        ("chat-compat jsonl", true),
        ("messages-v1 jsonl", true),
    ] {
        let is_chat = label.starts_with("chat-compat");
        let (base_url, server) = if is_chat {
            spawn_batch_chat_compat_server().await
        } else {
            spawn_batch_messages_v1_server().await
        };
        let config = build_auto_detect_batch_config(&base_url, "stalled-test-model");
        let expected = if is_chat {
            "chat-compat batch output"
        } else {
            "messages-v1 batch output"
        };
        let result = run_batch(
            "Reply with exactly the fallback text.".to_string(),
            BatchRunOpts {
                max_turns: Some(1),
                format: if jsonl {
                    OutputFormat::Jsonl
                } else {
                    OutputFormat::Text
                },
                ..Default::default()
            },
            &config,
        )
        .await
        .expect("batch run should succeed");
        let expected = format!("{expected}\nEdit attempt limit reached (1). No workspace changes recorded. Task remains incomplete.");
        if jsonl {
            assert_batch_jsonl_response(&result.output_lines, &expected);
        } else {
            assert_eq!(
                result.output_lines,
                vec![expected],
                "{label}: unexpected output"
            );
        }
        server.abort();
    }
}

#[tokio::test]
async fn slow_fallback_post_surfaces_error_promptly() {
    let (base_url, server) = spawn_slow_fallback_server().await;
    let config = build_chat_compat_config(&base_url, "timeout-test-model");
    let client = vexcoder::api::ApiClient::new(&config).expect("client should build");
    let started = Instant::now();
    let result = client.create_stream(&single_user_message("test")).await;
    assert!(result.is_err(), "slow fallback POST must surface an error");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "slow fallback path should fail promptly; elapsed={:?}",
        started.elapsed()
    );
    server.abort();
}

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
