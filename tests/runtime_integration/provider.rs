//! A model server that plays one script. Each step is written once and sent in either protocol.

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::State,
    http::{StatusCode, header},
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
    /// Headers and then nothing, until the client goes away.
    Silent,
}

struct Script {
    protocol: Protocol,
    window: usize,
    steps: Vec<Step>,
    requests: Mutex<Vec<Value>>,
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
    pub async fn start(protocol: Protocol, window: usize, steps: Vec<Step>) -> Self {
        let script = Arc::new(Script {
            protocol,
            window,
            steps,
            requests: Mutex::default(),
        });
        let router = Router::new()
            .route("/props", get(props))
            .route(protocol.path(), post(answer))
            .with_state(Arc::clone(&script));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://{}{}",
            listener.local_addr().unwrap(),
            protocol.path()
        );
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

    pub fn request_count(&self) -> usize {
        self.script.requests.lock().unwrap().len()
    }
}

async fn props(State(script): State<Arc<Script>>) -> Json<Value> {
    Json(json!({"default_generation_settings": {"n_ctx": script.window}, "total_slots": 1}))
}

/// After the last step every answer is the text "finished".
async fn answer(State(script): State<Arc<Script>>, Json(body): Json<Value>) -> Response {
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
        Some(Step::Answer(calls, end)) => match script.protocol {
            Protocol::ChatCompat => chat_calls(&calls, end),
            Protocol::MessagesV1 => messages_calls(&calls, end),
        },
        None => match script.protocol {
            Protocol::ChatCompat => {
                chat(json!({"role": "assistant", "content": "finished"}), None)
                    + &chat(json!({}), Some("stop"))
                    + "data: [DONE]\n\n"
            }
            Protocol::MessagesV1 => {
                let block = json!({"type": "text", "text": ""});
                let delta = json!({"type": "text_delta", "text": "finished"});
                message_start() + &message_block(0, block, delta) + &message_end("end_turn")
            }
        },
    };
    (StatusCode::OK, head, text).into_response()
}

fn chat(delta: Value, finish: Option<&str>) -> String {
    let choice = json!({"index": 0, "delta": delta, "finish_reason": finish});
    let chunk = json!({"id": "m", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": [choice]});
    format!("data: {chunk}\n\n")
}

fn chat_calls(calls: &[(&str, &str, String)], end: End) -> String {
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
        End::Calls => out + &chat(json!({}), Some("tool_calls")) + "data: [DONE]\n\n",
        End::Limit => out + &chat(json!({}), Some("length")) + "data: [DONE]\n\n",
        End::Lost => out,
    }
}

fn event(body: Value) -> String {
    format!(
        "event: {}\ndata: {body}\n\n",
        body["type"].as_str().unwrap()
    )
}

fn message_start() -> String {
    event(json!({"type": "message_start", "message": {
        "id": "m", "type": "message", "role": "assistant", "content": [], "model": "m",
        "stop_reason": null, "stop_sequence": null,
        "usage": {"input_tokens": 1, "output_tokens": 0}
    }}))
}

fn message_block(index: usize, block: Value, delta: Value) -> String {
    event(json!({"type": "content_block_start", "index": index, "content_block": block}))
        + &event(json!({"type": "content_block_delta", "index": index, "delta": delta}))
        + &event(json!({"type": "content_block_stop", "index": index}))
}

fn message_end(reason: &str) -> String {
    event(json!({
        "type": "message_delta", "usage": {"output_tokens": 9},
        "delta": {"stop_reason": reason, "stop_sequence": null}
    })) + &event(json!({"type": "message_stop"}))
}

fn messages_calls(calls: &[(&str, &str, String)], end: End) -> String {
    let mut out = message_start();
    for (index, (id, name, arguments)) in calls.iter().enumerate() {
        let block = json!({"type": "tool_use", "id": id, "name": name, "input": {}});
        let delta = json!({"type": "input_json_delta", "partial_json": arguments});
        out += &message_block(index, block, delta);
    }
    match end {
        End::Calls => out + &message_end("tool_use"),
        End::Limit => out + &message_end("max_tokens"),
        End::Lost => out,
    }
}

/// The calls and results the model was told about, in order: `(ID, tool, arguments or result)`.
pub fn told(protocol: Protocol, request: &Value) -> Vec<(String, String, Value)> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut out = Vec::new();
    for message in request["messages"].as_array().unwrap() {
        let none = Vec::new();
        match protocol {
            Protocol::ChatCompat => {
                for call in message["tool_calls"].as_array().unwrap_or(&none) {
                    let function = &call["function"];
                    let arguments = serde_json::from_str(function["arguments"].as_str().unwrap());
                    out.push((
                        text(&call["id"]),
                        text(&function["name"]),
                        arguments.unwrap(),
                    ));
                }
                if message["role"] == "tool" {
                    let id = text(&message["tool_call_id"]);
                    out.push((id, "result".into(), message["content"].clone()));
                }
            }
            Protocol::MessagesV1 => {
                for block in message["content"].as_array().unwrap_or(&none) {
                    if block["type"] == "tool_use" {
                        let (id, name) = (text(&block["id"]), text(&block["name"]));
                        out.push((id, name, block["input"].clone()));
                    } else if block["type"] == "tool_result" {
                        let id = text(&block["tool_use_id"]);
                        out.push((id, "result".into(), block["content"].clone()));
                    }
                }
            }
        }
    }
    out
}
