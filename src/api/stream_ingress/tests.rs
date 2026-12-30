use super::*;
use crate::runtime::RuntimeSignal;
use axum::Router;
use axum::routing::get;
use futures::stream;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

mod local_retry;
mod stream_lifecycle;

#[tokio::test]
async fn plan_05_counted_bytes_reach_both_receivers() {
    use axum::{http::header, routing::post};
    use serde_json::json;
    for path in ["/v1/messages", "/v1/chat/completions"] {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let router = Router::new().route(
            path,
            post(
                move |headers: axum::http::HeaderMap, body: Bytes| async move {
                    tx.send((headers, body)).unwrap();
                    "ok"
                },
            ),
        );
        let (server, addr) = crate::test_support::spawn_axum_server(router).await;
        let http = reqwest::Client::new();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(header::ACCEPT, "text/event-stream".parse().unwrap());
        headers.insert("x-request-id", "probe".parse().unwrap());
        let mut expected =
            json!({"messages":[{"role":"user","content":"δ\nread"}],"stream":true,"max_tokens":77});
        let mut request =
            PreparedRequest::encode(format!("http://{addr}{path}"), headers, expected.clone())
                .unwrap();
        for streaming in [true, false] {
            if !streaming {
                request = request.fallback().unwrap();
                expected["stream"] = false.into();
            }
            assert_eq!(
                request.body.as_ref(),
                serde_json::to_vec(&expected).unwrap()
            );
            request
                .send(&http)
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
            let (headers, raw) = rx.recv().await.unwrap();
            assert_eq!(headers["x-request-id"], "probe");
            assert_eq!(
                headers[header::ACCEPT],
                if streaming {
                    "text/event-stream"
                } else {
                    "application/json"
                }
            );
            assert_eq!(raw.len(), request.len());
            assert_eq!(raw, request.body);
        }
        server.abort();
        let _ = server.await;
    }
}

#[tokio::test]
async fn plan_05_model_connection_rejects_replay_frames() {
    use axum::{http::header, routing::post};
    use serde_json::json;
    let frame = json!({"version":1,"task_id":"t","pulse":1,"seq":1,"frame_id":"evt:t:1:1",
        "emitted_at":"2026-04-25T02:20:30Z","source":"runtime","signal":{"type":"pulse_start","input":"hello"}});
    let event = format!("data: {frame}\n\n");
    let mut replay = StreamParser::new();
    let accepted = replay.process(event.as_bytes()).unwrap();
    assert_eq!(accepted.len(), 1);
    assert_eq!(accepted[0].task_id, "t");
    assert!(replay.checkpoint().is_some());

    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let response = event.clone();
        let router = Router::new().route(
            "/",
            post(move |_: Bytes| {
                count.fetch_add(1, Ordering::SeqCst);
                let data = response.clone();
                async move { ([(header::CONTENT_TYPE, "text/event-stream")], data) }
            }),
        );
        let (server, addr) = crate::test_support::spawn_axum_server(router).await;
        let request = PreparedRequest::encode(
            format!("http://{addr}/"),
            Default::default(),
            json!({"stream":true}),
        )
        .unwrap();
        let result = open_signal_stream(reqwest::Client::new(), request, protocol, "fixture").await;
        server.abort();
        let _ = server.await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(
            result.is_err(),
            "{protocol:?} accepted a runtime frame from a model connection"
        );
        let error = result.err().unwrap();
        assert!(
            matches!(
                error.downcast_ref::<crate::api::stream::StreamError>(),
                Some(crate::api::stream::StreamError::Mixed)
            ),
            "{error:#}"
        );
    }
}
