pub(crate) async fn spawn_batch_chat_compat_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/v1/messages", get(missing_probe_handler))
                .route(
                    "/v1/chat/completions",
                    get(probe_chat_handler).post(stalled_chat_text_handler),
                ),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

pub(crate) async fn spawn_batch_messages_v1_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route(
                    "/v1/messages",
                    get(probe_messages_handler).post(stalled_messages_text_handler),
                )
                .route("/v1/chat/completions", get(missing_probe_handler)),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

pub(crate) async fn spawn_tool_calls_json_args_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/v1/messages", get(missing_probe_handler))
                .route(
                    "/v1/chat/completions",
                    get(probe_chat_handler).post(tool_calls_json_args_chat_handler),
                ),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

pub(crate) async fn spawn_auto_detect_messages_v1_tool_calls_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route(
                    "/v1/messages",
                    get(probe_messages_handler).post(tool_calls_messages_v1_handler),
                )
                .route("/v1/chat/completions", get(missing_probe_handler)),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

pub(crate) async fn spawn_auto_detect_chat_tagged_tool_call_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/v1/messages", get(missing_probe_handler))
                .route(
                    "/v1/chat/completions",
                    get(probe_chat_handler).post(tagged_tool_call_chat_handler),
                ),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

pub(crate) async fn spawn_auto_detect_messages_tagged_tool_call_server() -> (String, JoinHandle<()>)
{
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route(
                    "/v1/messages",
                    get(probe_messages_handler).post(tagged_tool_call_messages_v1_handler),
                )
                .route("/v1/chat/completions", get(missing_probe_handler)),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

async fn streaming_messages_v1_text_handler(Json(payload): Json<Value>) -> Response {
    if !stream_requested(&payload) {
        return Json(json!({"id":"msg-stream-text","type":"message","role":"assistant","model":"stream-test-model","content":[{"type":"text","text":"fast acknowledgement"}],"stop_reason":"end_turn","stop_sequence":null,"usage":{"input_tokens":8,"output_tokens":2}})).into_response();
    }

    (
        [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
        concat!(
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-stream-text\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"stream-test-model\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":8,\"output_tokens\":1}}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"fast acknowledgement\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":2}}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"
        ),
    )
        .into_response()
}

async fn spawn_messages_v1_stream_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route("/v1/messages", post(streaming_messages_v1_text_handler)),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

async fn tool_calls_json_args_chat_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return no_initial_sse_response();
    }
    Json(json!({"id":"chatcmpl-json-args","object":"chat.completion","created":1,"model":"test-model","choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":[{"index":0,"id":"call_json_args_1","type":"function","function":{"name":"read_file","arguments":json!({"path":"src/main.rs","offset":1,"limit":50}).to_string()}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}})).into_response()
}

async fn tool_calls_messages_v1_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return no_initial_sse_response();
    }
    Json(json!({"id":"msg-tool-fallback","type":"message","role":"assistant","model":"test-model","content":[{"type":"tool_use","id":"toolu_auto_1","name":"read_file","input":{"path":"src/lib.rs"}}],"stop_reason":"tool_use","stop_sequence":null,"usage":{"input_tokens":10,"output_tokens":5}})).into_response()
}

async fn tagged_tool_call_chat_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return (
            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<function=read_file>\\n<parameter=path>src/main.rs</parameter>\\n</function>\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        )
            .into_response();
    }

    Json(json!({"id":"chatcmpl-tagged-tool","object":"chat.completion","created":1,"model":"test-model","choices":[{"index":0,"message":{"role":"assistant","content":"<function=read_file>\n<parameter=path>src/main.rs</parameter>\n</function>"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}})).into_response()
}

async fn tagged_tool_call_messages_v1_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return (
            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
            concat!(
                "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-tagged-tool\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"test-model\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n\n",
                "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"<function=read_file>\\n<parameter=path>src/lib.rs</parameter>\\n</function>\"}}\n\n",
                "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":5}}\n\n",
                "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"
            ),
        )
            .into_response();
    }

    Json(json!({"id":"msg-tagged-tool","type":"message","role":"assistant","model":"test-model","content":[{"type":"text","text":"<function=read_file>\n<parameter=path>src/lib.rs</parameter>\n</function>"}],"stop_reason":"end_turn","stop_sequence":null,"usage":{"input_tokens":10,"output_tokens":5}})).into_response()
}

async fn slow_non_stream_handler(_payload: Json<Value>) -> Response {
    tokio::time::sleep(Duration::from_millis(400)).await;
    Json(json!({"error": "too slow"})).into_response()
}

async fn spawn_slow_fallback_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/v1/chat/completions", post(slow_non_stream_handler))
                .route("/v1/messages", post(slow_non_stream_handler)),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

fn assert_batch_jsonl_response(output_lines: &[String], expected_response: &str) {
    assert_eq!(
        output_lines.len(),
        2,
        "expected one pulse record and one summary"
    );
    let turn_record: Value = serde_json::from_str(&output_lines[0]).unwrap();
    assert_eq!(
        turn_record.get("response").and_then(Value::as_str),
        Some(expected_response)
    );
    assert_eq!(turn_record.get("pulse").and_then(Value::as_u64), Some(1));
    let summary_record: Value = serde_json::from_str(&output_lines[1]).unwrap();
    assert_eq!(
        summary_record.get("summary").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        summary_record.get("status").and_then(Value::as_str),
        Some("MaxTurnsReached")
    );
    assert_eq!(
        summary_record.get("total_turns").and_then(Value::as_u64),
        Some(1)
    );
}
