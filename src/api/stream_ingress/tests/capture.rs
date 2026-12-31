use super::*;
use axum::{Router, body::Bytes, http::header, routing::post};
use futures::TryStreamExt;
use std::sync::{Arc, Mutex};

pub(super) async fn capture(
    protocol: ModelProtocol,
    reply: String,
    fallback: bool,
    remote: bool,
) -> Vec<RuntimeEnvelope> {
    let (frames, error) = capture_stream(protocol, reply, fallback, remote).await;
    assert!(error.is_none(), "{error:?}");
    frames
}

pub(super) async fn capture_stream(
    protocol: ModelProtocol,
    reply: String,
    fallback: bool,
    remote: bool,
) -> (Vec<RuntimeEnvelope>, Option<String>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let count = seen.clone();
    let app = Router::new().route(
        "/",
        post(move |payload: Bytes| {
            let mut bodies = count.lock().unwrap();
            bodies.push(serde_json::from_slice::<Value>(&payload).unwrap());
            let body = if fallback && bodies.len() == 1 {
                String::new()
            } else {
                reply.clone()
            };
            async move {
                (
                    [(
                        header::CONTENT_TYPE,
                        if fallback {
                            "application/json"
                        } else {
                            "text/event-stream"
                        },
                    )],
                    body,
                )
            }
        }),
    );
    let (server, addr) = crate::test_support::spawn_axum_server(app).await;
    let host = if remote { "model.invalid" } else { "127.0.0.1" };
    let http = reqwest::Client::builder()
        .no_proxy()
        .resolve(host, addr)
        .build()
        .unwrap();
    let request = PreparedRequest::encode(
        format!("http://{host}:{}/", addr.port()),
        Default::default(),
        json!({"stream":true,"max_tokens":512}),
    )
    .unwrap();
    // The first frame can fail when opening the stream. Keep any earlier
    // dispatches visible when a later frame fails.
    let mut frames = Vec::new();
    let outcome = async {
        let mut stream =
            crate::api::stream_ingress::open_signal_stream(http, request, protocol, "probe")
                .await?;
        while let Some(frame) = stream.try_next().await? {
            frames.push(frame);
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    let error = outcome.err().map(|e| e.to_string());
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.emitted_at, "2026-05-12T00:00:00.000Z");
        assert_eq!(frame.task_id, "api_stream_41");
        assert_eq!(frame.seq as usize, index + 1);
    }
    server.abort();
    let _ = server.await;
    let bodies = seen.lock().unwrap();
    assert_eq!(bodies.len(), 1 + usize::from(fallback));
    for (n, b) in bodies.iter().enumerate() {
        assert_eq!(*b, json!({"stream":n==0,"max_tokens":512}));
    }
    (frames, error)
}
