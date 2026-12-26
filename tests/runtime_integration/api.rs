//! The local API: the program `vex serve`, read over SSE.

use super::provider::Protocol;
use super::surfaces::{Cancel, LIMIT, Run, Script, TASK, Workspace};
use futures::StreamExt;
use serde_json::{Value, json};
use std::io::{Read, Seek};
use std::time::{Duration, Instant};
use tokio::process::Command;
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal};

pub const TASK_ID: &str = "task-rows";

pub struct Api {
    server: tokio::process::Child,
    client: reqwest::Client,
    url: String,
    key: String,
}

/// Starts of a server whose free port somebody else took first.
const STARTS: usize = 5;

impl Api {
    /// Starts `vex serve` with the options that `command` has already. Another program can take
    /// the free port before the server has it, so a server that ended is started again with
    /// another port. Only the own server knows the key.
    pub async fn start(mut command: Command) -> Self {
        let start = Instant::now();
        let mut ended = Vec::new();
        command.arg("serve");
        while ended.len() < STARTS {
            let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = free.local_addr().unwrap().port();
            drop(free);
            let key = format!("test-{}-{port}-{}", std::process::id(), ended.len());
            let mut said = tempfile::tempfile().unwrap();
            command
                .env("VEX_API_HOST", "127.0.0.1")
                .env("VEX_API_PORT", port.to_string())
                .env("VEX_API_KEY", &key)
                .kill_on_drop(true)
                .stdout(std::process::Stdio::null())
                .stderr(said.try_clone().unwrap());
            let mut api = Self {
                server: command.spawn().unwrap(),
                client: reqwest::Client::builder().no_proxy().build().unwrap(),
                url: format!("http://127.0.0.1:{port}/v1/"),
                key,
            };
            let mut answer;
            let status = loop {
                let request = api.client.get(api.url.clone() + "tasks");
                let request = request.bearer_auth(&api.key).timeout(LIMIT / 4);
                match request.send().await {
                    Ok(good) if good.status().is_success() => return api,
                    Ok(other) => answer = other.status().to_string(),
                    Err(error) => answer = error.to_string(),
                }
                if let Some(status) = api.server.try_wait().unwrap() {
                    break status.to_string();
                }
                if start.elapsed() > LIMIT {
                    break "still running".into();
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            };
            let mut text = String::new();
            said.rewind().unwrap();
            said.read_to_string(&mut text).unwrap();
            ended.push(format!(
                "port {port}: {status}, last answer {answer}: {text}"
            ));
            if start.elapsed() > LIMIT {
                break;
            }
        }
        panic!("the local API did not start:\n{}", ended.join("\n"));
    }

    /// Reap the child before the test process exits and closes its captured streams.
    pub async fn stop(mut self) {
        self.server.kill().await.unwrap();
    }

    pub async fn post(&self, path: &str, body: &Value) -> reqwest::Response {
        let request = self.client.post(self.url.clone() + path);
        let answer = request
            .bearer_auth(&self.key)
            .json(body)
            .send()
            .await
            .unwrap();
        assert!(answer.status().is_success(), "{:?}", answer.text().await);
        answer
    }

    /// Runs one pulse. `seen` gets each event as it comes. `limit` is the longest silence.
    pub async fn pulse(
        &self,
        task: &str,
        limit: Duration,
        mut seen: impl AsyncFnMut(&RuntimeEnvelope),
    ) -> Vec<RuntimeEnvelope> {
        let submit =
            json!({"type": "submit_input", "request_id": "r1", "task_id": TASK_ID, "input": task});
        let mut stream = self.post("pulses", &submit).await.bytes_stream();
        let (mut wire, mut envelopes) = (Vec::new(), Vec::new());
        while let Some(bytes) = tokio::time::timeout(limit, stream.next()).await.unwrap() {
            wire.extend_from_slice(&bytes.unwrap());
            while let Some(end) = wire.windows(2).position(|pair| pair == b"\n\n") {
                let frame = String::from_utf8(wire.drain(..end + 2).collect()).unwrap();
                let Some(data) = frame.trim().strip_prefix("data:") else {
                    continue;
                };
                let envelope: RuntimeEnvelope = serde_json::from_str(data).unwrap();
                seen(&envelope).await;
                envelopes.push(envelope);
            }
        }
        envelopes
    }

    /// The answer of the user to an approval request.
    pub async fn decide(&self, envelope: &RuntimeEnvelope, approve: bool) {
        let RuntimeSignal::ApprovalRequest {
            capability, scope, ..
        } = &envelope.signal
        else {
            panic!("no approval request: {envelope:?}");
        };
        let mut body = json!({
            "type": "deny_capability", "request_id": envelope.request_id,
            "task_id": TASK_ID, "capability": capability
        });
        if approve {
            body["type"] = json!("approve_capability");
            body["scope"] = json!(scope);
        }
        self.post("approve", &body).await;
    }
}

pub async fn local_api(protocol: Protocol, script: &Script) -> Run {
    let space = Workspace::new(protocol, script).await;
    let api = Api::start(space.program()).await;
    let interrupt = json!({"type": "interrupt", "request_id": "r2", "task_id": TASK_ID});
    let mut interrupted = false;
    let seen = async |envelope: &RuntimeEnvelope| {
        if matches!(envelope.signal, RuntimeSignal::ApprovalRequest { .. }) {
            match script.cancel {
                Cancel::BeforeResult => drop(api.post("interrupt", &interrupt).await),
                _ => api.decide(envelope, script.approve).await,
            }
        }
        let result = matches!(envelope.signal, RuntimeSignal::ToolCallCompleted { .. });
        if script.cancel == Cancel::AfterResult && result && !interrupted {
            interrupted = true;
            let start = Instant::now();
            while space.provider.request_count() < 2 {
                assert!(start.elapsed() < LIMIT, "no second request");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            api.post("interrupt", &interrupt).await;
        }
    };
    let envelopes = api.pulse(TASK, LIMIT, seen).await;
    api.stop().await;
    space.finish(envelopes)
}
