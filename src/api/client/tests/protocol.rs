use super::*;
use std::sync::RwLock;

fn assert_local_runtime_client(
    model_url: &str,
    configured_protocol: ModelProtocol,
    expected_api_protocol: ApiProtocol,
    expected_request_url: &str,
) {
    let config = local_stream_test_config(model_url.to_string(), configured_protocol);
    let client = ApiClient::new(&config).expect("client should build");
    assert_eq!(client.api_protocol(), expected_api_protocol);
    assert_eq!(client.request_url(), expected_request_url);
    assert_eq!(client.protocol(), configured_protocol);
}

#[test]
fn protocol_inference_and_url_adaptation_for_local_shapes() {
    for (url, expected) in [
        ("http://localhost:8000/v1/messages", ApiProtocol::MessagesV1),
        (
            "http://localhost:8000/v1/chat/completions",
            ApiProtocol::ChatCompat,
        ),
        ("http://127.0.0.1:8000/messages/v1", ApiProtocol::MessagesV1),
        ("http://localhost:8000/v1", ApiProtocol::MessagesV1),
    ] {
        assert_eq!(
            infer_api_protocol(url),
            expected,
            "inference mismatch for {url}"
        );
    }

    for (input, messages_url, chat_url) in [
        (
            "http://127.0.0.1:8000/messages/v1",
            "http://127.0.0.1:8000/v1/messages",
            "http://127.0.0.1:8000/v1/chat/completions",
        ),
        (
            "http://127.0.0.1:8000/messages/v1/",
            "http://127.0.0.1:8000/v1/messages",
            "http://127.0.0.1:8000/v1/chat/completions",
        ),
        (
            "http://localhost:8000/v1/chat/completions",
            "http://localhost:8000/v1/messages",
            "http://localhost:8000/v1/chat/completions",
        ),
        (
            "http://localhost:8000/v1",
            "http://localhost:8000/v1/messages",
            "http://localhost:8000/v1/chat/completions",
        ),
        (
            "http://localhost:8000/v1/messages",
            "http://localhost:8000/v1/messages",
            "http://localhost:8000/v1/chat/completions",
        ),
    ] {
        assert_eq!(adapt_to_messages_v1_url(input), messages_url);
        assert_eq!(adapt_to_chat_compat_url(input), chat_url);
    }
}

#[test]
fn local_runtime_request_url_respects_configured_protocol() {
    for (url, proto, api_proto, req_url) in [
        (
            "http://localhost:8000/v1/messages",
            ModelProtocol::MessagesV1,
            ApiProtocol::MessagesV1,
            "http://localhost:8000/v1/messages",
        ),
        (
            "http://localhost:8000/v1",
            ModelProtocol::MessagesV1,
            ApiProtocol::MessagesV1,
            "http://localhost:8000/v1/messages",
        ),
        (
            "http://localhost:8000/v1",
            ModelProtocol::ChatCompat,
            ApiProtocol::ChatCompat,
            "http://localhost:8000/v1/chat/completions",
        ),
    ] {
        assert_local_runtime_client(url, proto, api_proto, req_url);
    }
}

#[test]
fn native_protocol_overrides_configured_for_bare_base_url() {
    let client = ApiClient {
        http: reqwest::Client::new(),
        api_key: None,
        model: Arc::new(RwLock::new("test".to_string())),
        supplementary_system_prompt: Arc::new(RwLock::new(None)),
        api_url: "http://localhost:8000/v1".to_string(),
        api_client_explicit_protocol: None,
        probe_timeout_ms: 2000,
        read_profile: Default::default(),
        projection: Default::default(),
        model_backend: ModelBackendKind::LocalRuntime,
        model_protocol: ModelProtocol::MessagesV1,
        tool_call_mode: ToolCallMode::Structured,
        tool_policy: ToolPolicy::Full,
        model_headers: reqwest::header::HeaderMap::new(),
        temperature: 0.3,
        top_p: 1.0,
        max_tokens: 4096,
        stop_sequences: Vec::new(),
        reasoning_budget: 0,
        project_instructions: None,
        notes_content: None,
        extra_tool_definitions: Vec::new(),
        server_info: Arc::new(RwLock::new(Some(ServerInfo {
            n_ctx: 65536,
            n_batch: 2048,
            model: "test".to_string(),
            native_protocol: Some(ModelProtocol::ChatCompat),
        }))),
        tls_verification_disabled: false,
        #[cfg(test)]
        mock_stream_producer: None,
    };
    assert_eq!(
        client.api_protocol(),
        ApiProtocol::ChatCompat,
        "native protocol must override configured"
    );
    assert_eq!(
        client.request_url(),
        "http://localhost:8000/v1/chat/completions"
    );
}

#[test]
fn base_url_explicit_protocol_controls_request_url() {
    let mut config = crate::config::Config::default_for_tui();
    config.model_name = "local/test-model".to_string();
    config.model_url.clear();
    config.api_client.base_url = "http://127.0.0.1:8787".to_string();
    config.api_client.explicit_protocol = Some(ModelProtocol::ChatCompat);

    let client = ApiClient::new(&config).expect("client should build");

    assert_eq!(client.protocol(), ModelProtocol::ChatCompat);
    assert_eq!(client.api_protocol(), ApiProtocol::ChatCompat);
    assert_eq!(
        client.request_url(),
        "http://127.0.0.1:8787/v1/chat/completions"
    );
}

#[test]
fn explicit_model_url_paths_remain_authoritative_over_discovery() {
    let chat_compat_config = local_stream_test_config(
        "http://localhost:8000/v1/chat/completions".to_string(),
        ModelProtocol::MessagesV1,
    );
    let chat_compat_client = ApiClient::new(&chat_compat_config).expect("client should build");
    chat_compat_client.set_server_info(ServerInfo {
        native_protocol: Some(ModelProtocol::MessagesV1),
        ..ServerInfo::default()
    });
    assert_eq!(chat_compat_client.api_protocol(), ApiProtocol::ChatCompat);
    assert_eq!(
        chat_compat_client.request_url(),
        "http://localhost:8000/v1/chat/completions"
    );

    let messages_config = local_stream_test_config(
        "http://localhost:8000/v1/messages".to_string(),
        ModelProtocol::ChatCompat,
    );
    let messages_client = ApiClient::new(&messages_config).expect("client should build");
    messages_client.set_server_info(ServerInfo {
        native_protocol: Some(ModelProtocol::ChatCompat),
        ..ServerInfo::default()
    });
    assert_eq!(messages_client.api_protocol(), ApiProtocol::MessagesV1);
    assert_eq!(
        messages_client.request_url(),
        "http://localhost:8000/v1/messages"
    );
}

use super::projection::Projection;
impl ApiClient {
    /// Capture both production encodings at the receiver, without a model or retry.
    pub(crate) async fn sent_messages(messages: &[ApiMessage]) -> [Vec<Value>; 2] {
        Self::capture(messages, None).await
    }

    async fn capture(messages: &[ApiMessage], profile: Option<(usize, bool)>) -> [Vec<Value>; 2] {
        async fn handler(State(log): State<RequestLog>, Json(p): Json<Value>) -> impl IntoResponse {
            log.lock().unwrap().push(p);
            axum::http::StatusCode::BAD_REQUEST
        }
        let mut bodies = Vec::new();
        for (path, protocol) in [
            ("/v1/messages", ModelProtocol::MessagesV1),
            ("/v1/chat/completions", ModelProtocol::ChatCompat),
        ] {
            let requests: RequestLog = Arc::new(Mutex::new(Vec::new()));
            let routes = Router::new().route(path, post(handler));
            let (server, addr) = spawn_axum_server(routes.with_state(requests.clone())).await;
            let mut config = local_stream_test_config(format!("http://{addr}{path}"), protocol);
            if let Some((window, targeted)) = profile {
                config.api_client.read_profile.context_tokens = Some(window);
                config.api_client.read_profile.targeted = targeted;
            }
            let mut client = ApiClient::new(&config).expect("client");
            if profile.is_some() {
                client = client
                    .with_notes_content(Some(format!("note one\n{}", "δ ".repeat(1800))))
                    .with_project_instructions(Some(format!(
                        "rule one\r\n{}",
                        "rule ".repeat(2700)
                    )));
            }

            if let Some((window, _)) = profile {
                client.set_server_info(ServerInfo {
                    n_ctx: window as u32,
                    ..Default::default()
                });
            }
            if let Ok(mut stream) = client.create_stream(messages).await {
                while futures::StreamExt::next(&mut stream).await.is_some() {}
            }
            server.abort();
            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 1, "{path}");
            if let Some((window, targeted)) = profile {
                super::projection::check_profile(&client, &requests[0], path, window, targeted);
            }
            let rows: Vec<_> = client
                .projection
                .lock()
                .unwrap()
                .take()
                .into_iter()
                .collect();
            assert_eq!(rows.len(), 1);
            let received = Projection::of(
                if path == "/v1/messages" {
                    "messages"
                } else {
                    "chat"
                },
                &requests[0],
            );
            assert_eq!(rows[0]["projected_prompt_bytes"], received.len());
            assert_eq!(rows[0]["projected_prompt_xxh3"], received.digest());
            let body = requests[0]["messages"].as_array().unwrap();
            let delivered: Vec<_> = body
                .iter()
                .flat_map(|m| {
                    let chat = m.get("tool_call_id").into_iter();
                    let blocks = m["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|b| b.get("tool_use_id"));
                    chat.chain(blocks)
                })
                .collect();
            assert_eq!(rows[0]["delivered_call_ids"], json!(delivered));
            bodies.push(requests[0]["messages"].as_array().unwrap().clone());
        }
        bodies.try_into().unwrap()
    }
}

/// The fingerprint of the shared start is for this program. No server knows such a field.
#[tokio::test]
async fn a_request_has_only_the_fields_of_its_protocol() {
    let mut messages = single_user_message("hello");
    messages[0].cache_hint = Some("fp-0123456789abcdef".into());
    for body in ApiClient::sent_messages(&messages).await {
        let sent = body.last().unwrap();
        assert_eq!(*sent, json!({ "role": "user", "content": "hello" }));
    }
}

#[tokio::test]
async fn read_profile_preflight_on_both_receivers() {
    let _env_lock = crate::test_support::ENV_LOCK.lock().await;
    for window in [4096, 8192] {
        for targeted in [false, true] {
            ApiClient::capture(&single_user_message("read a.rs"), Some((window, targeted))).await;
        }
    }
}
