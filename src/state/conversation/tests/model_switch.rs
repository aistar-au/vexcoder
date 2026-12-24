//! After a model switch nothing that was learned from the model before limits the next one.
use super::super::*;
use crate::api::client::ApiClient;
use crate::runtime::backend::ModelProtocol;
use crate::test_support::spawn_axum_server;
use crate::types::{ApiMessage, Content};
use anyhow::Result;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, http::StatusCode};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

fn message(role: &str, text: impl Into<String>) -> ApiMessage {
    ApiMessage {
        role: role.into(),
        content: Content::Text(text.into()),
        cache_hint: None,
    }
}

/// The reported window and the number of messages in the request that came after it.
type Server = (Arc<AtomicU32>, Arc<Mutex<Vec<usize>>>);

async fn props(State((window, _)): State<Server>) -> Response {
    match window.load(Ordering::SeqCst) {
        0 => StatusCode::NOT_FOUND.into_response(),
        n_ctx => Json(json!({"default_generation_settings": {"n_ctx": n_ctx}})).into_response(),
    }
}

async fn answer(State((_, sent)): State<Server>, Json(body): Json<Value>) -> StatusCode {
    sent.lock()
        .unwrap()
        .push(body["messages"].as_array().unwrap().len());
    StatusCode::BAD_REQUEST
}

#[tokio::test]
async fn plan_08_a_model_switch_takes_the_window_of_the_new_model() -> Result<()> {
    // Window before, window after (0: not reported), window used, whole history sent
    for (before, after, used, whole) in [
        (8_192, 32_768, 32_768, true),
        (32_768, 8_192, 8_192, false),
        (8_192, 0, 8_192, false),
        (32_768, 0, 8_192, false),
        (32_768, 32_768, 32_768, true),
    ] {
        let state: Server = (Arc::new(AtomicU32::new(before)), Arc::default());
        let routes = Router::new()
            .route("/props", get(props))
            .route("/v1/messages", post(answer));
        let (server, addr) = spawn_axum_server(routes.with_state(state.clone())).await;
        let mut config = crate::config::Config::default_for_tui();
        config.model_name = "local/one".into();
        config.model_url = format!("http://{addr}/v1/messages");
        config.model_protocol = ModelProtocol::MessagesV1;
        let client = ApiClient::new(&config)?;
        client.populate_server_info().await;
        assert_eq!(client.budget().window, before as usize);
        let mut manager = ConversationManager::new_mock(client, HashMap::new());
        for pulse in 0..12 {
            let ask = format!("request {pulse} {}", "word ".repeat(1_000));
            manager.api_messages.push(message("user", ask));
            manager.api_messages.push(message("assistant", "ok"));
        }
        manager.learn_from_refusal(&anyhow::anyhow!("prompt too long"), 10);
        state.0.store(after, Ordering::SeqCst);
        let protocol = manager.client.server_info().unwrap().native_protocol;

        manager.set_model_name("local/two");
        assert!(
            manager
                .send_message("Which file is it?".into(), None)
                .await
                .is_err()
        );
        server.abort();

        let budget = manager.client.budget();
        assert_eq!((budget.window, budget.known), (used, after > 0));
        assert_eq!(
            manager.client.server_info().unwrap().native_protocol,
            protocol
        );
        let sent = state.1.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "{before} -> {after}");
        assert_eq!(sent[0] == 25, whole, "{before} -> {after}: {sent:?}");
    }
    Ok(())
}
