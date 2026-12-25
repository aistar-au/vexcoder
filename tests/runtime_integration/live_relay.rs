//! Stands between the program and a model server. It passes every byte on and keeps it.

use super::live_judge::CHANGES;
use super::live_record::Exchange;
use super::provider::Protocol;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::response::Response;
use futures::StreamExt;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

pub type Files = BTreeMap<String, Vec<u8>>;

/// The files of the workspace that belong to the task.
pub fn files(root: &Path) -> Files {
    let mut found = Files::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy();
            let name = name.replace('\\', "/");
            let own = [".git", ".vex", "models", "src/prompts"].contains(&&*name);
            if own || name.ends_with("__pycache__") {
                continue;
            }
            match path.is_dir() {
                true => folders.push(path),
                false => drop(found.insert(name, std::fs::read(path).unwrap())),
            }
        }
    }
    found
}

pub fn changed(before: &Files, now: &Files) -> Vec<String> {
    let names = before.keys().chain(now.keys());
    let mut names: Vec<String> = names
        .filter(|n| before.get(*n) != now.get(*n))
        .cloned()
        .collect();
    names.sort();
    names.dedup();
    names
}

struct Kept {
    server: String,
    protocol: Protocol,
    root: PathBuf,
    before: Files,
    /// Damage the first call that changes a file.
    fault: Mutex<bool>,
    /// Each request, and its answer byte for byte.
    exchanges: Mutex<Vec<(Value, Vec<u8>)>>,
    client: reqwest::Client,
}

pub struct Relay {
    kept: Arc<Kept>,
    pub url: String,
    task: JoinHandle<()>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Relay {
    pub async fn start(server: String, protocol: Protocol, root: &Path, fault: bool) -> Self {
        let kept = Arc::new(Kept {
            server,
            protocol,
            root: root.to_path_buf(),
            before: files(root),
            fault: Mutex::new(fault),
            exchanges: Mutex::default(),
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
        });
        let router = Router::new().fallback(pass).with_state(Arc::clone(&kept));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { kept, url, task }
    }

    pub fn exchanges(&self) -> Vec<Value> {
        let exchanges = self.kept.exchanges.lock().unwrap();
        let whole = |(exchange, answer): &(Value, Vec<u8>)| {
            let mut exchange = exchange.clone();
            exchange["response"] = json!(String::from_utf8_lossy(answer));
            exchange
        };
        exchanges.iter().map(whole).collect()
    }

    pub fn changed(&self) -> Vec<String> {
        changed(&self.kept.before, &files(&self.kept.root))
    }
}

async fn pass(State(kept): State<Arc<Kept>>, request: Request) -> Response {
    let (head, body) = request.into_parts();
    let url = kept.server.clone() + head.uri.path();
    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    // The search for the protocol reads the same address with GET.
    let asks = head.method == axum::http::Method::POST && head.uri.path() == kept.protocol.path();
    let mut place = None;
    if asks {
        let now = changed(&kept.before, &files(&kept.root));
        let sent: Value = serde_json::from_slice(&body).unwrap();
        let mut exchanges = kept.exchanges.lock().unwrap();
        place = Some(exchanges.len());
        exchanges.push((json!({"changed_files": now, "request": sent}), Vec::new()));
    }
    let passed = kept.client.request(head.method, url);
    let passed = passed.header("content-type", "application/json").body(body);
    let answer = passed.send().await.unwrap();
    let mut back = Response::builder().status(answer.status());
    if let Some(kind) = answer.headers().get("content-type") {
        back = back.header("content-type", kind);
    }
    let Some(place) = place else {
        return back
            .body(Body::from(answer.bytes().await.unwrap()))
            .unwrap();
    };
    if *kept.fault.lock().unwrap() {
        let mut text = answer.text().await.unwrap();
        let mut exchanges = kept.exchanges.lock().unwrap();
        if let Some(fault) = damage(kept.protocol, &mut text) {
            *kept.fault.lock().unwrap() = false;
            exchanges[place].0["fault"] = fault;
        }
        exchanges[place].1 = text.clone().into_bytes();
        return back.body(Body::from(text)).unwrap();
    }
    let stream = answer.bytes_stream().inspect(move |part| {
        if let Ok(part) = part {
            kept.exchanges.lock().unwrap()[place]
                .1
                .extend_from_slice(part);
        }
    });
    back.body(Body::from_stream(stream)).unwrap()
}

/// Takes the new text out of an answer whose only call changes a file. The rest stays as it was.
fn damage(protocol: Protocol, answer: &mut String) -> Option<Value> {
    let exchange = json!({"changed_files": [], "request": {}, "response": answer});
    let exchange: Exchange = serde_json::from_value(exchange).unwrap();
    let calls = exchange.answer(protocol).calls;
    let [call] = &calls[..] else { return None };
    if !CHANGES.contains(&&*call.name) {
        return None;
    }
    let mut input: Value = serde_json::from_str(&call.arguments).ok()?;
    let field = match &*call.name {
        "edit_file" => "new_str",
        "apply_patch" => "patch",
        _ => "content",
    };
    input.as_object_mut()?.remove(field)?;
    // The pieces of the arguments are JSON strings on the wire. The first one gets all of the new
    // text, the others none.
    let mut rest = Some(input.to_string());
    let lines = answer.split('\n').map(|line| {
        let Some(mut data) = line
            .strip_prefix("data: ")
            .and_then(|data| serde_json::from_str::<Value>(data).ok())
        else {
            return line.to_string();
        };
        let part = match protocol {
            Protocol::ChatCompat => {
                data.pointer_mut("/choices/0/delta/tool_calls/0/function/arguments")
            }
            Protocol::MessagesV1 => data.pointer_mut("/delta/partial_json"),
        };
        match part.filter(|part| part.as_str().is_some_and(|text| !text.is_empty())) {
            Some(part) => *part = json!(rest.take().unwrap_or_default()),
            None => return line.to_string(),
        }
        format!("data: {data}")
    });
    let damaged = lines.collect::<Vec<_>>().join("\n");
    *answer = damaged;
    Some(json!({"tool": call.name, "field": field}))
}
