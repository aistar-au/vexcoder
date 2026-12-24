//! A streamed answer that ends early: ask once more, or say that it is incomplete.
use super::*;

const HEADER: &str = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"role\":\"assistant\",\"model\":\"x\",\"content\":[],\"usage\":{\"input_tokens\":11,\"output_tokens\":0}}}\n\n";
const CALL: &str = "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"a\",\"name\":\"read_file\",\"input\":{}}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"a\\\"}\"}}\n\nevent: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n";

/// Streams `body` and closes. A request without streaming gets a complete answer.
async fn run(body: String) -> (usize, Vec<RuntimeSignal>) {
    type Shared = (RequestLog, String);
    async fn handler(
        State((log, body)): State<Shared>,
        Json(request): Json<Value>,
    ) -> impl IntoResponse {
        log.lock().unwrap().push(request.clone());
        if request["stream"] == true {
            return ([(header::CONTENT_TYPE, "text/event-stream")], body).into_response();
        }
        Json(
            json!({ "id": "f", "type": "message", "role": "assistant", "model": "x",
            "content": [{ "type": "text", "text": "from fallback" }], "stop_reason": "end_turn" }),
        )
        .into_response()
    }
    let log: RequestLog = Arc::new(Mutex::new(Vec::new()));
    let routes = Router::new().route("/v1/messages", post(handler));
    let (server, addr) = spawn_axum_server(routes.with_state((log.clone(), body))).await;
    let url = format!("http://{addr}/v1/messages");
    let client = ApiClient::new(&local_stream_test_config(url, ModelProtocol::MessagesV1)).unwrap();
    let stream = client.create_stream(&single_user_message("Hi")).await;
    let items: Vec<_> = stream.unwrap().collect().await;
    server.abort();
    let signals = items.into_iter().map(|item| item.unwrap().signal).collect();
    let sent = log.lock().unwrap().len();
    (sent, signals)
}

fn incomplete(signals: &[RuntimeSignal]) -> bool {
    signals.iter().any(
        |signal| matches!(signal, RuntimeSignal::Error { code, .. } if code == "incomplete_stream"),
    )
}

#[tokio::test]
async fn plan_05_header_only_asks_once_more() {
    let (sent, signals) = run(HEADER.into()).await;
    assert_eq!(sent, 2);
    assert!(!incomplete(&signals));
    assert!(signals.iter().any(
        |signal| matches!(signal, RuntimeSignal::TranscriptBlockDelta { delta, .. } if delta == "from fallback")
    ));
}

#[tokio::test]
async fn plan_05_whole_call_without_an_end_is_incomplete() {
    let (sent, signals) = run(format!("{HEADER}{CALL}")).await;
    assert_eq!(sent, 1, "an answer with content is never asked for again");
    assert!(incomplete(&signals));
}
