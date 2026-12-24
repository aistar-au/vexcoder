//! The local API: the program `vex serve`, read over SSE.

use super::compare::state_of;
use super::events::{Event, Log};
use super::provider::Protocol;
use super::surfaces::{Cancel, LIMIT, Run, Script, TASK, Workspace};
use futures::StreamExt;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal};

const TASK_ID: &str = "task-rows";

/// Returns the envelopes as well.
pub async fn local_api(protocol: Protocol, script: &Script) -> (Run, Vec<RuntimeEnvelope>) {
    let space = Workspace::new(protocol, script).await;
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let mut command = space.program();
    command
        .arg("serve")
        .env("VEX_API_HOST", "127.0.0.1")
        .env("VEX_API_PORT", port.to_string())
        .env("VEX_API_KEY", "test")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let _server = command.spawn().unwrap();
    let url = |path: &str| format!("http://127.0.0.1:{port}/v1/{path}");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let start = Instant::now();
    while client.get(url("health")).send().await.is_err() {
        assert!(start.elapsed() < LIMIT, "the local API did not start");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let post = |path: &str, body: Value| client.post(url(path)).bearer_auth("test").json(&body);
    let submit =
        json!({"type": "submit_input", "request_id": "r1", "task_id": TASK_ID, "input": TASK});
    let interrupt = json!({"type": "interrupt", "request_id": "r2", "task_id": TASK_ID});
    let response = post("pulses", submit).send().await.unwrap();
    assert!(response.status().is_success());
    let mut stream = response.bytes_stream();
    let (mut wire, mut log, mut envelopes) = (Vec::new(), Log::default(), Vec::new());
    let mut interrupted = false;
    while let Some(bytes) = tokio::time::timeout(LIMIT, stream.next()).await.unwrap() {
        wire.extend_from_slice(&bytes.unwrap());
        while let Some(end) = wire.windows(2).position(|pair| pair == b"\n\n") {
            let frame = String::from_utf8(wire.drain(..end + 2).collect()).unwrap();
            let Some(data) = frame.trim().strip_prefix("data:") else {
                continue;
            };
            let envelope: RuntimeEnvelope = serde_json::from_str(data).unwrap();
            log.envelope(&envelope);
            let asked = matches!(log.events.last(), Some(Event::Approval { .. }));
            let kind = serde_json::to_value(&envelope.signal).unwrap();
            if asked && kind["type"] == "approval_request" {
                let (path, body) = match (script.cancel, script.approve) {
                    (Cancel::BeforeResult, _) => ("interrupt", interrupt.clone()),
                    (_, approve) => {
                        let mut body = json!({
                            "type": "deny_capability", "request_id": envelope.request_id,
                            "task_id": TASK_ID, "capability": kind["capability"]
                        });
                        if approve {
                            body["type"] = json!("approve_capability");
                            body["scope"] = kind["scope"].clone();
                        }
                        ("approve", body)
                    }
                };
                let answer = post(path, body).send().await.unwrap();
                assert!(answer.status().is_success(), "{:?}", answer.text().await);
            }
            let result = matches!(log.events.last(), Some(Event::Result { .. }));
            if script.cancel == Cancel::AfterResult && result && !interrupted {
                interrupted = true;
                while space.provider.request_count() < 2 {
                    assert!(start.elapsed() < LIMIT, "no second request");
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                let answer = post("interrupt", interrupt.clone()).send().await.unwrap();
                assert!(answer.status().is_success(), "{:?}", answer.text().await);
            }
            envelopes.push(envelope);
        }
    }
    let state = state_of(&log.events, &envelopes);
    let failed = |e: &&RuntimeEnvelope| matches!(e.signal, RuntimeSignal::Error { .. });
    let errors = envelopes.iter().filter(failed).count();
    (space.finish(log.events, state, errors), envelopes)
}
