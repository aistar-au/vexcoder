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
