use super::*;
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{Request, header},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;

type Script = (ModelProtocol, Vec<String>, Arc<AtomicUsize>);

// Consume the entire follow-up request before replying so the client can finish sending it.
async fn answer(
    State((protocol, call, requests)): State<Script>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    assert!(body["messages"].is_array());
    let first = requests.fetch_add(1, Ordering::SeqCst) == 0;
    let frames = if first { call } else { finished(protocol) };
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        frames.concat(),
    )
}

fn router(script: Script) -> Router {
    // A window that has room for the arguments, so the token budget refuses nothing here.
    let props = json!({ "default_generation_settings": { "n_ctx": 4 * LIMIT }, "total_slots": 1 });
    Router::new()
        .route("/props", get(move || async move { Json(props) }))
        .route("/v1/chat/completions", post(answer))
        .route("/v1/messages", post(answer))
        .layer(DefaultBodyLimit::disable())
        .with_state(script)
}

pub(super) async fn serve(
    protocol: ModelProtocol,
    text: &str,
) -> (String, Arc<AtomicUsize>, JoinHandle<()>) {
    let frames = call(protocol, text);
    assert!(frames.len() > 16 && frames.iter().all(|frame| frame.len() < LIMIT / 4));
    assert!(frames.concat().len() > LIMIT * 5 / 4);
    let requests = Arc::new(AtomicUsize::new(0));
    let router = router((protocol, frames, Arc::clone(&requests)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, requests, server)
}

#[tokio::test]
async fn follow_up_reads_the_entire_upload_before_replying() {
    for (protocol, path) in [
        (ModelProtocol::MessagesV1, "/v1/messages"),
        (ModelProtocol::ChatCompat, "/v1/chat/completions"),
    ] {
        let requests = Arc::new(AtomicUsize::new(1));
        let server = router((protocol, vec![], requests.clone()));
        let received = Arc::new(AtomicUsize::new(0));
        let count = received.clone();
        // The final fragment also exercises the route above the default body limit.
        let mut upload = serde_json::to_vec(&json!({"messages":[]})).unwrap();
        upload.resize(2 * LIMIT + 1, b' ');
        let chunks = [LIMIT, LIMIT, 1].into_iter().map(move |size| {
            count.fetch_add(size, Ordering::SeqCst);
            Ok::<_, std::io::Error>(upload.drain(..size).collect::<Vec<_>>())
        });
        let request = Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from_stream(futures::stream::iter(chunks)))
            .unwrap();
        let response = server.oneshot(request).await.unwrap();
        assert_eq!(response.status(), 200, "{protocol:?}");
        assert_eq!(
            received.load(Ordering::SeqCst),
            2 * LIMIT + 1,
            "{protocol:?}"
        );
        assert_eq!(requests.load(Ordering::SeqCst), 2);
    }
}
