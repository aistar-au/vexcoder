//! A pulse that stops early must leave a conversation that can go on.
//!
//! The checks look at what the model server receives and at the recorded
//! outcomes, so they still hold when the code between the two is rewritten.

use super::*;
use crate::api::client::MockStreamProducer;
use crate::config::Config;
use crate::runtime::backend::SignalStream;
use crate::runtime::{ModelProtocol, PulseOutcome};
use crate::test_support::{RequestLog, spawn_axum_server};
use crate::tools::ToolOperator;
use crate::types::ApiMessage;
use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use std::sync::Mutex;

const PROTOCOLS: [ModelProtocol; 2] = [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1];

fn events(frames: &[Value]) -> String {
    frames.iter().map(|f| format!("data: {f}\n\n")).collect()
}

fn answer(protocol: ModelProtocol) -> String {
    match protocol {
        ModelProtocol::ChatCompat => events(&[
            json!({"choices":[{"index":0,"delta":{"content":"ok"},"finish_reason":null}]}),
            json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}),
        ]),
        ModelProtocol::MessagesV1 => events(&[
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
            json!({"type":"message_stop"}),
        ]),
    }
}

/// One reply with two calls of a command that runs for 30 seconds.
fn two_slow_commands(protocol: ModelProtocol) -> String {
    let input = if cfg!(windows) {
        json!({"command":"ping","args":["-n","30","127.0.0.1"]})
    } else {
        json!({"command":"sleep","args":["30"]})
    }
    .to_string();
    let ids = ["call_a", "call_b"];
    let mut frames = Vec::new();
    match protocol {
        ModelProtocol::ChatCompat => {
            for (index, id) in ids.iter().enumerate() {
                frames.push(
                    json!({"choices":[{"index":0,"finish_reason":null,"delta":{"tool_calls":[
                    {"index":index,"id":id,"type":"function",
                     "function":{"name":"run_command","arguments":input}}]}}]}),
                );
            }
            frames.push(json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}));
        }
        ModelProtocol::MessagesV1 => {
            for (index, id) in ids.iter().enumerate() {
                frames.push(
                    json!({"type":"content_block_start","index":index,"content_block":
                    {"type":"tool_use","id":id,"name":"run_command","input":{}}}),
                );
                frames.push(json!({"type":"content_block_delta","index":index,"delta":
                    {"type":"input_json_delta","partial_json":input}}));
                frames.push(json!({"type":"content_block_stop","index":index}));
            }
            frames.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}));
            frames.push(json!({"type":"message_stop"}));
        }
    }
    events(&frames)
}

struct Session {
    ctx: RuntimeContext,
    updates: mpsc::UnboundedReceiver<UiUpdate>,
    requests: RequestLog,
    server: tokio::task::JoinHandle<()>,
}

impl Session {
    /// Starts a model server that sends `first`, or stays silent when it is
    /// `None`, and then answers every later request.
    async fn new(protocol: ModelProtocol, first: Option<String>) -> Self {
        let requests = RequestLog::default();
        let log = Arc::clone(&requests);
        let reply = post(move |Json(body): Json<Value>| {
            let is_first = {
                let mut log = log.lock().unwrap();
                log.push(body);
                log.len() == 1
            };
            let first = first.clone();
            async move {
                let text = match (is_first, first) {
                    (true, Some(first)) => first,
                    (true, None) => std::future::pending().await,
                    (false, _) => answer(protocol),
                };
                ([("content-type", "text/event-stream")], text)
            }
        });
        let router = Router::new()
            .route("/v1/chat/completions", reply.clone())
            .route("/v1/messages", reply);
        let (server, addr) = spawn_axum_server(router).await;
        let mut config = Config::default_for_tui();
        config.model_url = format!("http://{addr}");
        config.model_protocol = protocol;
        let (tx, updates) = mpsc::unbounded_channel();
        let manager = ConversationManager::new(
            ApiClient::new(&config).unwrap(),
            ToolOperator::new(std::env::temp_dir()),
        );
        Self {
            ctx: RuntimeContext::new(manager, tx, CancellationToken::new()),
            updates,
            requests,
            server,
        }
    }

    async fn until(&mut self, stop: fn(&UiUpdate) -> bool) {
        wait_for(&mut self.updates, stop).await;
    }

    async fn until_requested(&self) {
        let asked = async {
            while self.requests.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), asked)
            .await
            .expect("the model server got no request");
    }

    async fn cancel_then_ask_again(mut self) -> (Value, Vec<PulseOutcome>) {
        self.ctx.cancel_pulse();
        self.until(is_complete).await;
        self.ctx.start_pulse("second question".to_string());
        self.until(is_complete).await;
        self.server.abort();
        let outcomes = outcomes(&self.ctx).await;
        let requests = self.requests.lock().unwrap();
        assert_eq!(requests.len(), 2, "one request for each pulse");
        (requests[1].clone(), outcomes)
    }
}

fn is_complete(update: &UiUpdate) -> bool {
    matches!(update, UiUpdate::PulseComplete)
}

async fn wait_for(
    updates: &mut mpsc::UnboundedReceiver<UiUpdate>,
    stop: impl Fn(&UiUpdate) -> bool,
) {
    loop {
        let update = tokio::time::timeout(Duration::from_secs(10), updates.recv())
            .await
            .expect("the pulse stopped sending updates")
            .expect("the update channel closed");
        if stop(&update) {
            return;
        }
        match update {
            UiUpdate::ToolApprovalRequest(request) => {
                let _ = request.response_tx.send(true);
            }
            UiUpdate::Error(message) => panic!("the pulse failed: {message}"),
            _ => {}
        }
    }
}

async fn outcomes(ctx: &RuntimeContext) -> Vec<PulseOutcome> {
    let conversation = ctx.conversation.lock().await;
    let doc = conversation.task_doc().expect("a task document");
    assert!(doc.active_pulse.is_none(), "a pulse is still open");
    doc.completed_turns
        .iter()
        .map(|turn| turn.outcome.clone())
        .collect()
}

/// Tool calls and tool answers in the order the model server sees them.
fn calls_and_answers(request: &Value) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    let mut add = |kind, id: &Value| found.push((kind, id.as_str().unwrap().to_string()));
    for message in request["messages"].as_array().unwrap() {
        for call in message["tool_calls"].as_array().into_iter().flatten() {
            add("call", &call["id"]);
        }
        if message["role"] == "tool" {
            add("answer", &message["tool_call_id"]);
        }
        for block in message["content"].as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("tool_use") => add("call", &block["id"]),
                Some("tool_result") => add("answer", &block["tool_use_id"]),
                _ => {}
            }
        }
    }
    found
}

#[tokio::test]
async fn plan_00_cancelled_pulse_lets_the_next_one_start() {
    for protocol in PROTOCOLS {
        let mut session = Session::new(protocol, None).await;
        session.ctx.start_pulse("first question".to_string());
        session.until_requested().await;

        let (request, outcomes) = session.cancel_then_ask_again().await;

        assert_eq!(outcomes, [PulseOutcome::Cancelled, PulseOutcome::Completed]);
        let last = request["messages"].as_array().unwrap().last().unwrap();
        assert!(last.to_string().contains("second question"), "{last}");
    }
}

#[tokio::test]
async fn plan_00_cancelled_command_is_answered() {
    for protocol in PROTOCOLS {
        let mut session = Session::new(protocol, Some(two_slow_commands(protocol))).await;
        session.ctx.start_pulse("first question".to_string());
        session
            .until(|update| matches!(update, UiUpdate::CommandSessionAttached { .. }))
            .await;

        let (request, outcomes) = session.cancel_then_ask_again().await;

        assert_eq!(outcomes, [PulseOutcome::Cancelled, PulseOutcome::Completed]);
        let seen = calls_and_answers(&request);
        let (calls, answers) = seen.split_at(seen.len() / 2);
        assert_eq!(calls.len(), 2, "{protocol:?}: {seen:?}");
        for (call, answer) in calls.iter().zip(answers) {
            assert_eq!(
                (call.0, answer.0),
                ("call", "answer"),
                "{protocol:?}: {seen:?}"
            );
            assert_eq!(call.1, answer.1, "{protocol:?}: {seen:?}");
        }
        assert_eq!(
            request
                .to_string()
                .matches("Cancelled before a result was recorded")
                .count(),
            2
        );
    }
}

#[tokio::test]
async fn plan_00_crashed_pulse_lets_the_next_one_start() {
    struct CrashesOnce(Mutex<bool>, MockApiClient);
    impl MockStreamProducer for CrashesOnce {
        fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
            let first = !std::mem::replace(&mut *self.0.lock().unwrap(), true);
            assert!(!first, "crash on purpose");
            self.1.create_mock_stream(messages)
        }
    }
    let answers = MockApiClient::new(vec![vec![answer(ModelProtocol::ChatCompat)]]);
    let client = ApiClient::new_mock(Arc::new(CrashesOnce(Mutex::new(false), answers)));
    let (tx, mut updates) = mpsc::unbounded_channel();
    let manager = ConversationManager::new_mock(client, HashMap::new());
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());

    ctx.start_pulse("first question".to_string());
    wait_for(&mut updates, |update| matches!(update, UiUpdate::Error(_))).await;
    ctx.start_pulse("second question".to_string());
    wait_for(&mut updates, is_complete).await;

    let outcomes = outcomes(&ctx).await;
    assert!(
        matches!(outcomes[0], PulseOutcome::Failed { .. }),
        "{outcomes:?}"
    );
    assert_eq!(outcomes[1], PulseOutcome::Completed);
}
