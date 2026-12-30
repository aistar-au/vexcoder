use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::test_support::spawn_axum_server;
use crate::tools::embed::{EmbeddingProvider, embed_texts};
use axum::{
    Json, Router,
    http::{StatusCode, Uri},
    response::{IntoResponse, Redirect},
    routing::post,
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};

fn config(url: &str, provider: EmbeddingProvider) -> EmbeddingConfig {
    EmbeddingConfig {
        provider,
        model: "fixture".into(),
        url: url.into(),
        api_key: Some("synthetic".into()),
        batch_size: 2,
    }
}

async fn hook(url: &str, path: &str) -> Result<()> {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        Default::default(),
    );
    manager.http_hooks.push(crate::config::HttpHookConfig {
        trigger: HookTrigger::PreTool,
        tool: "read_file".into(),
        url: url.into(),
        on_fail: HookOnFail::Abort,
    });
    manager
        .run_http_hooks(
            HookTrigger::PreTool,
            "read_file",
            &json!({"path":path}),
            Duration::from_secs(2),
        )
        .await
}

#[tokio::test]
async fn plan_05_visibility_keeps_requests_on_the_configured_origin() {
    let visits = Arc::new(AtomicUsize::new(0));
    let hits = visits.clone();
    let (second, other) = spawn_axum_server(Router::new().fallback(move || async move {
        hits.fetch_add(1, Ordering::SeqCst);
        StatusCode::FORBIDDEN
    }))
    .await;
    let (first, addr) = spawn_axum_server(Router::new().fallback(move || async move {
        Redirect::temporary(&format!("http://{other}/elsewhere"))
    }))
    .await;
    let base = format!("http://{addr}/private-path");
    let client = crate::net::http_client::model_client(&base, false).unwrap();
    let discovery = crate::api::client::protocol_discovery::discover_protocol(
        &base,
        &client,
        Duration::from_secs(2),
    )
    .await;
    assert!(discovery.is_err());
    let response = client
        .post(&base)
        .bearer_auth("fixture")
        .body("private")
        .send()
        .await
        .unwrap();
    let hook_error = hook(&base, "lib.rs").await.unwrap_err();
    for provider in [EmbeddingProvider::Compat, EmbeddingProvider::Native] {
        let error = embed_texts(&config(&base, provider), &["excerpt".into()])
            .await
            .unwrap_err();
        assert!(!format!("{error:#}").contains("private-path"));
    }
    assert_eq!(visits.load(Ordering::SeqCst), 0);
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert!(!format!("{hook_error:#}").contains("private-path"));
    first.abort();
    second.abort();
}

#[tokio::test]
async fn hook_sends_a_workspace_relative_path_and_omits_the_url_on_error() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (server, addr) = spawn_axum_server(Router::new().route(
        "/private-path",
        post(move |Json(body): Json<Value>| async move {
            tx.send(body).unwrap();
            StatusCode::FORBIDDEN
        }),
    ))
    .await;
    let url = format!("http://{addr}/private-path");
    assert!(hook(&url, "../outside").await.is_err());
    assert!(rx.try_recv().is_err());
    let error = hook(&url, "./src/lib.rs").await.unwrap_err().to_string();
    assert!(error.contains("403") && !error.contains("private-path"));
    let body = rx.try_recv().unwrap();
    assert_eq!(body["tool"], "read_file");
    assert_eq!(body["trigger"], "pre_tool");
    assert_eq!(body["path"], "src/lib.rs");
    assert!(body["timestamp_ms"].is_number());
    assert_eq!(body.as_object().unwrap().len(), 4);
    server.abort();
}

#[tokio::test]
async fn embedding_replies_match_the_input_positions() {
    async fn reply(uri: Uri, Json(body): Json<Value>) -> axum::response::Response {
        assert_eq!(body["model"], "fixture");
        let indices = match uri.path() {
            "/missing/embeddings" => vec![0],
            "/duplicate/embeddings" => vec![0, 0],
            "/range/embeddings" => vec![0, 2],
            "/error/embeddings" | "/error/api/embeddings" => {
                return (StatusCode::BAD_REQUEST, "PRIVATE").into_response();
            }
            "/good/embeddings" => {
                assert_eq!(body, json!({"model":"fixture","input":["a","b"]}));
                vec![1, 0]
            }
            "/good/api/embeddings" => {
                assert!(matches!(body["prompt"].as_str(), Some("a" | "b")));
                return Json(json!({"embedding":[u8::from(body["prompt"]=="b")]})).into_response();
            }
            _ => panic!("unexpected path"),
        };
        let data = indices
            .into_iter()
            .map(|i| json!({"index":i,"embedding":[i]}))
            .collect::<Vec<_>>();
        Json(json!({"data":data})).into_response()
    }
    let (server, addr) = spawn_axum_server(Router::new().fallback(reply)).await;
    let texts = ["a".into(), "b".into()];
    for path in ["missing", "duplicate", "range"] {
        let cfg = config(&format!("http://{addr}/{path}"), EmbeddingProvider::Compat);
        assert!(embed_texts(&cfg, &texts).await.is_err(), "{path}");
    }
    for provider in [EmbeddingProvider::Compat, EmbeddingProvider::Native] {
        let mut cfg = config(&format!("http://{addr}/good"), provider);
        assert_eq!(
            embed_texts(&cfg, &texts).await.unwrap(),
            vec![vec![0.], vec![1.]]
        );
        cfg.url = format!("http://{addr}/error");
        let err = embed_texts(&cfg, &texts).await.unwrap_err();
        assert!(err.to_string().contains("400") && !format!("{err:#}").contains("PRIVATE"));
    }
    server.abort();
}
