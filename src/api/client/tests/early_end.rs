//! A streamed answer that ends early: ask once more, or say that it is incomplete.
use super::*;

const HEADER: &str = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"role\":\"assistant\",\"model\":\"x\",\"content\":[],\"usage\":{\"input_tokens\":11,\"output_tokens\":0}}}\n\n";
const CALL: &str = "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"a\",\"name\":\"read_file\",\"input\":{}}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"a\\\"}\"}}\n\nevent: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n";

/// Streams `body` and closes. A request without streaming gets a complete answer.
async fn run(body: String) -> (usize, Vec<RuntimeSignal>) {
    let (sent, signals, _) = run_recorded(body).await;
    (sent, signals)
}

async fn run_recorded(body: String) -> (usize, Vec<RuntimeSignal>, Vec<Value>) {
    let (sent, stream, attempts) = ask(body.into()).await;
    let items: Vec<_> = stream.unwrap().collect().await;
    let signals = items.into_iter().map(|item| item.unwrap().signal).collect();
    (sent.lock().unwrap().len(), signals, attempts.rows())
}

async fn ask(body: Vec<u8>) -> (RequestLog, Result<SignalStream>, Attempts) {
    type Shared = (RequestLog, Vec<u8>);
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
    let attempts = Attempts::default();
    let hi = single_user_message("Hi");
    let stream = client.create_stream_limited(&hi, 64, &attempts).await;
    // The whole answer is on its way to the client, so the server can go when it was read.
    let stream = match stream {
        Ok(stream) => {
            let items: Vec<_> = stream.collect().await;
            let again: SignalStream = Box::pin(futures::stream::iter(items));
            Ok(again)
        }
        Err(error) => Err(error),
    };
    server.abort();
    (log, stream, attempts)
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

/// The answer came from the second request. The counts of the first one are not its counts.
#[tokio::test]
async fn each_request_has_its_own_counts() {
    let (_, _, rows) = run_recorded(HEADER.into()).await;
    let field = |name: &str| rows.iter().map(|row| row[name].clone()).collect::<Vec<_>>();
    assert_eq!(field("whole_input"), [json!(11), Value::Null]);
    assert_eq!(field("cache_read"), [Value::Null, Value::Null]);
    assert_eq!(
        field("outcome"),
        [json!("no_initial_sse_frame"), json!("whole_answer")]
    );
}

/// An answer that cannot be read has ended, too.
#[tokio::test]
async fn an_answer_that_is_no_text_has_an_outcome() {
    let (_, stream, attempts) = ask(b"data: \xff\xfe\n\n".to_vec()).await;
    assert!(stream.is_err());
    assert_eq!(attempts.rows()[0]["outcome"], json!("malformed"));
}
