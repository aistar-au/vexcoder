//! The local API: the program `vex serve`, read over SSE.

use super::provider::Protocol;
use super::surfaces::{Cancel, LIMIT, Run, Script, TASK, Workspace};
use futures::StreamExt;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::process::Command;
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal};

pub const TASK_ID: &str = "task-rows";

pub struct Api {
    _server: tokio::process::Child,
    client: reqwest::Client,
    url: String,
}

impl Api {
    /// Starts `vex serve` with the options that `command` has already.
    pub async fn start(mut command: Command) -> Self {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        command
            .arg("serve")
            .env("VEX_API_HOST", "127.0.0.1")
            .env("VEX_API_PORT", port.to_string())
            .env("VEX_API_KEY", "test")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let api = Self {
            _server: command.spawn().unwrap(),
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            url: format!("http://127.0.0.1:{port}/v1/"),
        };
        let start = Instant::now();
        while api
            .client
            .get(api.url.clone() + "health")
            .send()
            .await
            .is_err()
        {
            assert!(start.elapsed() < LIMIT, "the local API did not start");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        api
    }

    pub async fn post(&self, path: &str, body: &Value) -> reqwest::Response {
        let request = self.client.post(self.url.clone() + path);
        let answer = request.bearer_auth("test").json(body).send().await.unwrap();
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
    space.finish(envelopes)
}
