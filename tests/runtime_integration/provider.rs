//! A model server that plays one script. Each step is written once and sent in either protocol.

use super::egress::{cached, prompt_tokens};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures::StreamExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Protocol {
    ChatCompat,
    MessagesV1,
}

impl Protocol {
    pub const BOTH: [Self; 2] = [Self::ChatCompat, Self::MessagesV1];

    pub fn path(self) -> &'static str {
        match self {
            Self::ChatCompat => "/v1/chat/completions",
            Self::MessagesV1 => "/v1/messages",
        }
    }
}

/// How an answer with calls ends.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    Calls,
    /// The output limit was reached.
    Limit,
    /// The connection closes with no reason given.
    Lost,
}

#[derive(Clone)]
pub enum Step {
    /// The provider's own ID, the tool and the text of its arguments.
    Answer(Vec<(&'static str, &'static str, String)>, End),
    /// A call that the provider ran itself, and its result for the call with this ID. Only the
    /// messages protocol has such results.
    Ran(&'static str, &'static str),
    /// The last answer, when it is not "finished".
    Text(&'static str),
    /// Headers and then nothing, until the client goes away.
    Silent,
}

struct Script {
    protocol: Protocol,
    window: Option<usize>,
    steps: Vec<Step>,
    requests: Mutex<Vec<Value>>,
    questions: Mutex<Vec<String>>,
    hooks: Mutex<Vec<Value>>,
}

pub struct Provider {
    script: Arc<Script>,
    pub url: String,
    server: JoinHandle<()>,
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Provider {
    pub async fn start(protocol: Protocol, window: Option<usize>, steps: Vec<Step>) -> Self {
        let script = Arc::new(Script {
            protocol,
            window,
            steps,
            requests: Mutex::default(),
            questions: Mutex::default(),
            hooks: Mutex::default(),
        });
        let router = Router::new()
            .route("/props", get(props))
            .route("/hook", post(hook))
            .route(protocol.path(), post(answer).get(probe))
            .layer(middleware::from_fn_with_state(Arc::clone(&script), note))
            .with_state(Arc::clone(&script));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            script,
            url,
            server,
        }
    }

    pub fn requests(&self) -> Vec<Value> {
        self.script.requests.lock().unwrap().clone()
    }

    /// The paths that were asked for with GET, in order.
    pub fn questions(&self) -> Vec<String> {
        self.script.questions.lock().unwrap().clone()
    }

    /// What was sent to the address of the HTTP hooks.
    pub fn hooks(&self) -> Vec<Value> {
        self.script.hooks.lock().unwrap().clone()
    }

    pub fn request_count(&self) -> usize {
        self.script.requests.lock().unwrap().len()
    }
}

async fn note(State(script): State<Arc<Script>>, request: Request, next: Next) -> Response {
    if request.method() == Method::GET {
        let path = request.uri().path().to_string();
        script.questions.lock().unwrap().push(path);
    }
    next.run(request).await
}

async fn hook(State(script): State<Arc<Script>>, Json(body): Json<Value>) {
    script.hooks.lock().unwrap().push(body);
}

async fn props(State(script): State<Arc<Script>>) -> Response {
    let Some(window) = script.window else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let settings = json!({"n_ctx": window});
    Json(json!({"default_generation_settings": settings, "total_slots": 1})).into_response()
}

/// Vexcoder finds the protocol by asking which path answers with an event stream.
async fn probe() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/event-stream")], ": probe\n\n")
}

/// After the last step every answer is the text "finished".
async fn answer(State(script): State<Arc<Script>>, Json(body): Json<Value>) -> Response {
    let prompt = prompt_tokens(&body);
    let step = {
        let mut requests = script.requests.lock().unwrap();
        requests.push(body);
        script.steps.get(requests.len() - 1).cloned()
    };
    let head = [(header::CONTENT_TYPE, "text/event-stream")];
    let text = match step {
        Some(Step::Silent) => {
            let first = futures::stream::iter([Ok::<_, std::io::Error>(Bytes::from(": wait\n\n"))]);
            let silent = Body::from_stream(first.chain(futures::stream::pending()));
            return (StatusCode::OK, head, silent).into_response();
        }
        Some(Step::Ran(call, result_for)) => message_start(prompt) + &ran(prompt, call, result_for),
        Some(Step::Answer(calls, end)) => match script.protocol {
            Protocol::ChatCompat => chat_calls(prompt, &calls, end),
            Protocol::MessagesV1 => messages_calls(prompt, &calls, end),
        },
        Some(Step::Text(text)) => last(script.protocol, prompt, text),
        None => last(script.protocol, prompt, "finished"),
    };
    (StatusCode::OK, head, text).into_response()
}

fn last(protocol: Protocol, prompt: usize, text: &str) -> String {
    match protocol {
        Protocol::ChatCompat => {
            chat(json!({"role": "assistant", "content": text}), None) + &chat_end(prompt, "stop")
        }
        Protocol::MessagesV1 => {
            let block = json!({"type": "text", "text": ""});
            let delta = json!({"type": "text_delta", "text": text});
            message_start(prompt)
                + &message_block(0, block, delta)
                + &message_end(prompt, "end_turn")
        }
    }
}

fn chat(delta: Value, finish: Option<&str>) -> String {
    let choice = json!({"index": 0, "delta": delta, "finish_reason": finish});
    let chunk = json!({"id": "m", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": [choice]});
    format!("data: {chunk}\n\n")
}

fn chat_end(prompt: usize, reason: &str) -> String {
    let usage = json!({
        "prompt_tokens": prompt, "completion_tokens": 9, "total_tokens": prompt + 9,
        "prompt_tokens_details": {"cached_tokens": cached(prompt)}
    });
    let chunk = json!({"id": "m", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": [], "usage": usage});
    chat(json!({}), Some(reason)) + &format!("data: {chunk}\n\ndata: [DONE]\n\n")
}

fn chat_calls(prompt: usize, calls: &[(&str, &str, String)], end: End) -> String {
    let mut out = String::new();
    for (index, (id, name, arguments)) in calls.iter().enumerate() {
        // The arguments come in two pieces, as a real server sends them.
        let (first, rest) = arguments.split_at(arguments.len() / 2);
        let start = json!({"index": index, "id": id, "type": "function", "function": {"name": name, "arguments": first}});
        let more = json!({"index": index, "function": {"arguments": rest}});
        out += &chat(json!({"tool_calls": [start]}), None);
        out += &chat(json!({"tool_calls": [more]}), None);
    }
    match end {
        End::Calls => out + &chat_end(prompt, "tool_calls"),
        End::Limit => out + &chat_end(prompt, "length"),
        End::Lost => out,
    }
}

fn event(body: Value) -> String {
    format!(
        "event: {}\ndata: {body}\n\n",
        body["type"].as_str().unwrap()
    )
}

/// This protocol counts the cached tokens beside the others.
fn message_usage(prompt: usize, output: usize) -> Value {
    json!({
        "input_tokens": prompt - cached(prompt),
        "cache_read_input_tokens": cached(prompt),
        "output_tokens": output
    })
}

fn message_start(prompt: usize) -> String {
    event(json!({"type": "message_start", "message": {
        "id": "m", "type": "message", "role": "assistant", "content": [], "model": "m",
        "stop_reason": null, "stop_sequence": null,
        "usage": message_usage(prompt, 0)
    }}))
}

fn message_block(index: usize, block: Value, delta: Value) -> String {
    event(json!({"type": "content_block_start", "index": index, "content_block": block}))
        + &event(json!({"type": "content_block_delta", "index": index, "delta": delta}))
        + &event(json!({"type": "content_block_stop", "index": index}))
}

/// The counts come once more at the end. They are the same counts and no new ones.
fn message_end(prompt: usize, reason: &str) -> String {
    event(json!({
        "type": "message_delta", "usage": message_usage(prompt, 9),
        "delta": {"stop_reason": reason, "stop_sequence": null}
    })) + &event(json!({"type": "message_stop"}))
}

fn messages_calls(prompt: usize, calls: &[(&str, &str, String)], end: End) -> String {
    let mut out = message_start(prompt);
    for (index, (id, name, arguments)) in calls.iter().enumerate() {
        let block = json!({"type": "tool_use", "id": id, "name": name, "input": {}});
        // In two pieces, as above.
        let (first, rest) = arguments.split_at(arguments.len() / 2);
        out +=
            &event(json!({"type": "content_block_start", "index": index, "content_block": block}));
        for piece in [first, rest] {
            let delta = json!({"type": "input_json_delta", "partial_json": piece});
            out += &event(json!({"type": "content_block_delta", "index": index, "delta": delta}));
        }
        out += &event(json!({"type": "content_block_stop", "index": index}));
    }
    match end {
        End::Calls => out + &message_end(prompt, "tool_use"),
        End::Limit => out + &message_end(prompt, "max_tokens"),
        End::Lost => out,
    }
}

fn ran(prompt: usize, call: &str, result_for: &str) -> String {
    let (tool, start) = ("tool_use", "content_block_start");
    let input = json!({"path": "in.txt"});
    let blocks = [
        json!({"type": tool, "id": call, "name": "read_file", "input": input}),
        json!({"type": "tool_result", "tool_use_id": result_for, "content": "alpha", "is_error": false}),
        json!({"type": "text", "text": "finished"}),
    ];
    let block = |(index, block)| {
        event(json!({"type": start, "index": index, "content_block": block}))
            + &event(json!({"type": "content_block_stop", "index": index}))
    };
    let blocks: String = blocks.into_iter().enumerate().map(block).collect();
    blocks + &message_end(prompt, "end_turn")
}
