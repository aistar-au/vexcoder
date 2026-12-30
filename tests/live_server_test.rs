use axum::{
    Json, Router,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures::StreamExt;
use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;
use vexcoder::batch_mode::{BatchRunOpts, OutputFormat, run_batch};
use vexcoder::config::Config;
use vexcoder::runtime::{
    ModelBackend, ModelBackendKind, ModelProtocol, RuntimeSignal, ToolCallMode, ToolPolicy,
};
use vexcoder::types::{ApiMessage, Content, ModelProfile};

mod test_support {
    pub struct EnvLock(tokio::sync::Mutex<()>);
    impl EnvLock {
        pub const fn new() -> Self {
            Self(tokio::sync::Mutex::const_new(()))
        }
        pub async fn lock(&self) -> EnvLockGuard<'_> {
            EnvLockGuard {
                _guard: self.0.lock().await,
            }
        }
    }
    pub struct EnvLockGuard<'a> {
        _guard: tokio::sync::MutexGuard<'a, ()>,
    }
    impl EnvLockGuard<'_> {
        #[allow(unsafe_code)]
        pub fn set_var(&self, key: &str, val: impl AsRef<std::ffi::OsStr>) {
            unsafe { std::env::set_var(key, val) }
        }
        #[allow(unsafe_code)]
        pub fn remove_var(&self, key: &str) {
            unsafe { std::env::remove_var(key) }
        }
    }
    pub struct EnvRestore<'a> {
        _guard: &'a EnvLockGuard<'a>,
        key: &'static str,
        value: Option<std::ffi::OsString>,
    }
    impl<'a> EnvRestore<'a> {
        pub fn capture(guard: &'a EnvLockGuard<'a>, key: &'static str) -> Self {
            Self {
                _guard: guard,
                key,
                value: std::env::var_os(key),
            }
        }
    }
    impl Drop for EnvRestore<'_> {
        fn drop(&mut self) {
            match &self.value {
                Some(value) => self._guard.set_var(self.key, value),
                None => self._guard.remove_var(self.key),
            }
        }
    }
    pub static ENV_LOCK: EnvLock = EnvLock::new();
}

fn live_server_url() -> String {
    std::env::var("VEX_LIVE_SERVER_URL").unwrap_or_else(|_| "http://localhost:8000".to_string())
}

fn single_user_message(text: &str) -> Vec<ApiMessage> {
    vec![ApiMessage {
        role: "user".to_string(),
        content: Content::Text(text.to_string()),
        cache_hint: None,
    }]
}

async fn probe_server(base_url: &str) -> Option<String> {
    let url = format!("{}/v1/models", base_url.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: serde_json::Value = resp.json().await.ok()?;
    body.get("data")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|m| m.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            body.get("models")
                .and_then(|m| m.as_array())
                .and_then(|arr| arr.first())
                .and_then(|m| m.get("model"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string())
}

macro_rules! require_live_server {
    ($base_url:expr) => {
        match probe_server($base_url).await {
            Some(model) => { eprintln!("[live-server: connected to {} — model: {}]", $base_url, model); model }
            None => { eprintln!("[live-server: connection refused on {} — skipping test, set VEX_LIVE_SERVER_URL to override]", $base_url); return; }
        }
    };
}

#[path = "live_server_test/batch_verification.rs"]
mod batch_verification;
#[path = "live_server_test/logging.rs"]
mod logging;
#[path = "live_server_test/protocol.rs"]
mod protocol;
#[path = "live_server_test/tool_calls.rs"]
mod tool_calls;

fn make_config(
    base_url: &str,
    model_name: &str,
    endpoint: &str,
    protocol: ModelProtocol,
) -> Config {
    Config {
        model_token: None,
        model_name: model_name.to_string(),
        model_url: format!("{}/{}", base_url.trim_end_matches('/'), endpoint),
        model_url_skip_tls_check: false,
        working_dir: std::env::temp_dir(),
        model_backend: ModelBackendKind::LocalRuntime,
        model_protocol: protocol,
        tool_call_mode: ToolCallMode::Structured,
        tool_policy: ToolPolicy::Full,
        model_profile: ModelProfile {
            max_tokens: 256,
            temperature: 0.1,
            ..ModelProfile::default_for_backend(ModelBackendKind::LocalRuntime)
        },
        max_project_instructions_tokens: 0,
        max_memory_tokens: 0,
        sandbox: vexcoder::runtime::SandboxConfig::default(),
        model_headers: HeaderMap::new(),
        mcp_servers: Vec::new(),
        http_hooks: Vec::new(),
        compaction: vexcoder::config::CompactionConfig::default(),
        undo: vexcoder::config::UndoConfig::default(),
        search: vexcoder::config::SearchConfig::default(),
        notes_path: None,
        api: vexcoder::config::ApiConfig::default(),
        hooks: Vec::new(),
        auto_memory: vexcoder::config::AutoMemoryConfig::default(),
        api_client: vexcoder::config::ApiClientConfig::default(),
        force: false,
        bypass_policy: false,
        expand_context: false,
    }
}

pub(crate) fn build_chat_compat_config(base_url: &str, model_name: &str) -> Config {
    make_config(
        base_url,
        model_name,
        "v1/chat/completions",
        ModelProtocol::ChatCompat,
    )
}

pub(crate) fn build_messages_v1_config(base_url: &str, model_name: &str) -> Config {
    make_config(
        base_url,
        model_name,
        "v1/messages",
        ModelProtocol::MessagesV1,
    )
}

pub(crate) fn build_auto_detect_batch_config(base_url: &str, model_name: &str) -> Config {
    let mut config = build_messages_v1_config(base_url, model_name);
    config.model_url.clear();
    config.api_client.base_url = base_url.trim_end_matches('/').to_string();
    config.search.auto_index = false;
    config
}

fn stream_requested(payload: &Value) -> bool {
    payload.get("stream").and_then(Value::as_bool) == Some(true)
}

fn no_initial_sse_response() -> Response {
    (
        [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
        "",
    )
        .into_response()
}

async fn stalled_chat_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return no_initial_sse_response();
    }
    Json(json!({"id":"chatcmpl-stalled-fallback","object":"chat.completion","created":1,"model":"stalled-test-model","choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":[{"index":0,"id":"call_stalled_1","type":"function","function":{"name":"read_file","arguments":json!({"path":"src/lib.rs"}).to_string()}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":9,"completion_tokens":3,"total_tokens":12}})).into_response()
}

async fn stalled_messages_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return no_initial_sse_response();
    }
    Json(json!({"id":"msg-stalled-fallback","type":"message","role":"assistant","model":"stalled-test-model","content":[{"type":"tool_use","id":"toolu_stalled_1","name":"read_file","input":{"path":"src/lib.rs"}}],"stop_reason":"tool_use","stop_sequence":null,"usage":{"input_tokens":9,"output_tokens":3}})).into_response()
}

pub(crate) async fn spawn_stalled_server() -> (String, JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/v1/chat/completions", post(stalled_chat_handler))
                .route("/v1/messages", post(stalled_messages_handler)),
        )
        .await
        .unwrap();
    });
    (format!("http://{addr}"), server)
}

async fn probe_messages_handler() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
        "event: ping\ndata: {\"type\":\"ping\"}\n\n",
    )
}

async fn probe_chat_handler() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
        "data: {\"choices\":[]}\n\n",
    )
}

async fn missing_probe_handler() -> impl IntoResponse {
    axum::http::StatusCode::NOT_FOUND
}

async fn stalled_chat_text_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return no_initial_sse_response();
    }
    Json(json!({"id":"chatcmpl-batch-fallback","object":"chat.completion","created":1,"model":"stalled-test-model","choices":[{"index":0,"message":{"role":"assistant","content":"chat-compat batch output"},"finish_reason":"stop"}],"usage":{"prompt_tokens":9,"completion_tokens":3,"total_tokens":12}})).into_response()
}

async fn stalled_messages_text_handler(Json(payload): Json<Value>) -> Response {
    if stream_requested(&payload) {
        return no_initial_sse_response();
    }
    Json(json!({"id":"msg-batch-fallback","type":"message","role":"assistant","model":"stalled-test-model","content":[{"type":"text","text":"messages-v1 batch output"}],"stop_reason":"end_turn","stop_sequence":null,"usage":{"input_tokens":8,"output_tokens":2}})).into_response()
}

include!("live_server_test/servers.rs");
include!("live_server_test/responses.rs");
