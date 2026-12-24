//! The limit for the arguments of one call, over HTTP. It counts the bytes of the JSON text of the
//! arguments, as it is after the frames are decoded and before it is parsed. The arguments arrive in
//! fragments. Each frame is far below the limit for one frame, so only their sum can pass a limit.

use super::*;
use axum::{extract::State, http::header};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::process::Command;

const LIMIT: usize = 1_048_576;
const FRAGMENT: usize = 64 * 1024;
const BOTH: [ModelProtocol; 2] = [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1];

fn event(value: &Value) -> String {
    let name = value["type"].as_str();
    let name = name.map_or_else(String::new, |name| format!("event: {name}\n"));
    format!("{name}data: {value}\n\n")
}

fn chunk(delta: &Value, reason: Option<&str>) -> String {
    let choice = json!({ "index": 0, "delta": delta, "finish_reason": reason });
    event(&json!({ "id": "m", "choices": [choice] }))
}

/// Arguments of `write_file` whose JSON text has exactly this many bytes, and the content in them.
/// A quotation mark is one byte of content, two of JSON text and four in a frame. The letter is one
/// character of two bytes. So a limit that counts anything else than the JSON text is found.
fn arguments(bytes: usize) -> (String, String) {
    let empty = json!({ "path": "out.txt", "content": "" })
        .to_string()
        .len();
    let room = bytes - empty;
    let content = "\"é".repeat(room / 8) + &"a".repeat(room - room / 8 * 4);
    let text = json!({ "path": "out.txt", "content": content }).to_string();
    assert_eq!(text.len(), bytes);
    assert!(content.len() < bytes * 7 / 8);
    (text, content)
}

fn fragments(text: &str) -> Vec<&str> {
    let (mut parts, mut rest) = (Vec::new(), text);
    while !rest.is_empty() {
        let (part, more) = rest.split_at(rest.floor_char_boundary(FRAGMENT));
        parts.push(part);
        rest = more;
    }
    parts
}

/// The frames of one complete call.
fn call(protocol: ModelProtocol, text: &str) -> Vec<String> {
    let parts = fragments(text);
    let mut frames = Vec::new();
    if protocol == ModelProtocol::ChatCompat {
        let start =
            json!({ "index": 0, "id": "a", "function": { "name": "write_file", "arguments": "" } });
        frames.push(chunk(&json!({ "tool_calls": [start] }), None));
        for part in parts {
            let part = json!({ "index": 0, "function": { "arguments": part } });
            frames.push(chunk(&json!({ "tool_calls": [part] }), None));
        }
        frames.push(chunk(&json!({}), Some("tool_calls")));
        frames.push("data: [DONE]\n\n".into());
    } else {
        let block = json!({ "type": "tool_use", "id": "a", "name": "write_file", "input": {} });
        frames.push(event(&message_start()));
        frames.push(event(
            &json!({ "type": "content_block_start", "index": 0, "content_block": block }),
        ));
        for part in parts {
            let delta = json!({ "type": "input_json_delta", "partial_json": part });
            frames.push(event(
                &json!({ "type": "content_block_delta", "index": 0, "delta": delta }),
            ));
        }
        frames.push(event(&json!({ "type": "content_block_stop", "index": 0 })));
        frames.extend(message_end("tool_use"));
    }
    frames
}

fn message_start() -> Value {
    json!({ "type": "message_start", "message": { "id": "m", "type": "message", "role": "assistant",
        "content": [], "model": "m", "usage": { "input_tokens": 0, "output_tokens": 0 } } })
}

fn message_end(reason: &str) -> [String; 2] {
    let delta = json!({ "stop_reason": reason, "stop_sequence": null });
    [
        event(&json!({ "type": "message_delta", "delta": delta, "usage": { "output_tokens": 9 } })),
        event(&json!({ "type": "message_stop" })),
    ]
}

fn finished(protocol: ModelProtocol) -> Vec<String> {
    if protocol == ModelProtocol::ChatCompat {
        let text = chunk(&json!({ "content": "finished" }), None);
        return vec![
            text,
            chunk(&json!({}), Some("stop")),
            "data: [DONE]\n\n".into(),
        ];
    }
    let block = json!({ "type": "text", "text": "" });
    let delta = json!({ "type": "text_delta", "text": "finished" });
    let mut frames = vec![
        event(&message_start()),
        event(&json!({ "type": "content_block_start", "index": 0, "content_block": block })),
        event(&json!({ "type": "content_block_delta", "index": 0, "delta": delta })),
        event(&json!({ "type": "content_block_stop", "index": 0 })),
    ];
    frames.extend(message_end("end_turn"));
    frames
}

struct Outcome {
    requests: usize,
    code: Option<i32>,
    /// What the program printed, one JSON record for each line.
    records: Vec<Value>,
    /// Everything in the workspace that was not there before, with its text.
    files: Vec<(String, String)>,
}

type Script = (ModelProtocol, Vec<String>, Arc<AtomicUsize>);

/// Reads the whole request first. The second one carries the arguments back.
async fn answer(
    State((protocol, call, requests)): State<Script>,
    _request: axum::body::Bytes,
) -> impl IntoResponse {
    let first = requests.fetch_add(1, Ordering::SeqCst) == 0;
    let frames = if first { call } else { finished(protocol) };
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        frames.concat(),
    )
}

/// A server that sends the call first and then only text. Returns its address.
async fn serve(protocol: ModelProtocol, text: &str) -> (String, Arc<AtomicUsize>, JoinHandle<()>) {
    let frames = call(protocol, text);
    assert!(frames.len() > 16 && frames.iter().all(|frame| frame.len() < LIMIT / 4));
    assert!(frames.concat().len() > LIMIT * 5 / 4);
    let requests = Arc::new(AtomicUsize::new(0));
    // A window that has room for the arguments, so the token budget refuses nothing here.
    let props = json!({ "default_generation_settings": { "n_ctx": 4 * LIMIT }, "total_slots": 1 });
    let router = Router::new()
        .route("/props", get(move || async move { Json(props) }))
        .route("/v1/chat/completions", post(answer))
        .route("/v1/messages", post(answer))
        .layer(axum::extract::DefaultBodyLimit::disable())
        .with_state((protocol, frames, Arc::clone(&requests)));
    // With so little room, a server that does not read the request loses its answer every time.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    socket.bind(([127, 0, 0, 1], 0).into()).unwrap();
    let listener = socket.listen(16).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, requests, server)
}

/// What the runtime reads from the answer: the codes of its errors, the parsed arguments, and the
/// bytes of argument text that it passed on.
async fn signals(protocol: ModelProtocol, text: &str) -> (Vec<String>, Vec<Value>, usize) {
    let (address, _, server) = serve(protocol, text).await;
    let config = match protocol {
        ModelProtocol::ChatCompat => build_chat_compat_config(&address, "local/default"),
        ModelProtocol::MessagesV1 => build_messages_v1_config(&address, "local/default"),
    };
    let client = vexcoder::api::ApiClient::new(&config).unwrap();
    let question = single_user_message("Write out.txt");
    let mut stream = client.create_stream(&question).await.unwrap();
    let (mut codes, mut parsed, mut bytes) = (Vec::new(), Vec::new(), 0);
    while let Some(envelope) = stream.next().await {
        match envelope.unwrap().signal {
            RuntimeSignal::Error { code, .. } => codes.push(code),
            RuntimeSignal::ToolCallArgumentsDelta {
                delta, arguments, ..
            } => {
                bytes += delta.len();
                parsed.extend(arguments);
            }
            _ => {}
        }
    }
    server.abort();
    (codes, parsed, bytes)
}

async fn run(protocol: ModelProtocol, text: &str) -> Outcome {
    let (address, requests, server) = serve(protocol, text).await;
    let path = match protocol {
        ModelProtocol::ChatCompat => "/v1/chat/completions",
        ModelProtocol::MessagesV1 => "/v1/messages",
    };
    let (space, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::create_dir(space.path().join(".vex")).unwrap();
    let config = format!("model_url = \"{address}{path}\"\nmodel_name = \"local/default\"\n");
    std::fs::write(space.path().join(".vex/config.toml"), config).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_vex"));
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("VEX_") || name.contains("PROXY") {
            command.env_remove(&key);
        }
    }
    command
        .args(["-f", "-p", "Write out.txt", "-m", "jsonl", "exec"])
        .current_dir(space.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(90), command.output()).await;
    let output = output.expect("the program did not end").unwrap();
    server.abort();

    let printed = String::from_utf8(output.stdout).unwrap();
    let files = std::fs::read_dir(space.path()).unwrap();
    let files = files.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let files = files.filter(|name| name != ".vex");
    Outcome {
        requests: requests.load(Ordering::SeqCst),
        code: output.status.code(),
        records: printed
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect(),
        files: files
            .map(|name| {
                let text = std::fs::read_to_string(space.path().join(&name));
                (name, text.unwrap_or_default())
            })
            .collect(),
    }
}

fn status(outcome: &Outcome) -> &Value {
    let summary = outcome
        .records
        .iter()
        .find(|record| record["summary"] == true);
    &summary.expect("a summary")["status"]
}

/// What the program itself says, for the message of a failed assertion.
fn said(outcome: &Outcome) -> String {
    format!("response {}", outcome.records[0]["response"])
}

#[tokio::test]
async fn arguments_of_exactly_the_limit_run_once() {
    let (text, content) = arguments(LIMIT);
    let whole: Value = serde_json::from_str(&text).unwrap();
    for protocol in BOTH {
        let (codes, parsed, bytes) = signals(protocol, &text).await;
        assert_eq!((codes.len(), bytes), (0, LIMIT), "{protocol:?}: {codes:?}");
        assert!(
            parsed == [whole.clone()],
            "{protocol:?}: parsed once, as sent"
        );
        let outcome = run(protocol, &text).await;
        let said = said(&outcome);
        let end = (status(&outcome).as_str(), outcome.code, outcome.requests);
        assert_eq!(end, (Some("Completed"), Some(0), 2), "{protocol:?}: {said}");
        let same = outcome.files == [("out.txt".to_string(), content.clone())];
        assert!(same, "{protocol:?}: out.txt is not what was sent");
    }
}

#[tokio::test]
async fn one_byte_more_is_refused_and_nothing_runs() {
    let (text, _) = arguments(LIMIT + 1);
    for protocol in BOTH {
        let (codes, parsed, bytes) = signals(protocol, &text).await;
        assert_eq!(codes, ["tool_arguments_too_large"], "{protocol:?}");
        assert!(parsed.is_empty() && bytes <= LIMIT, "{protocol:?}: {bytes}");
        let outcome = run(protocol, &text).await;
        assert_eq!(status(&outcome), "Failed", "{protocol:?}");
        assert_eq!(
            (outcome.code, outcome.requests),
            (Some(1), 1),
            "{protocol:?}"
        );
        assert!(outcome.files.is_empty(), "{protocol:?}: a file was written");
        let pulse = &outcome.records[0];
        assert_eq!(
            pulse["response"],
            "stream error (tool_arguments_too_large): Tool arguments exceed 1048576 bytes",
            "{protocol:?}"
        );
        assert_eq!(pulse["changed_files"], json!([]), "{protocol:?}");
        assert_eq!(pulse["command_history"], json!([]), "{protocol:?}");
    }
}
