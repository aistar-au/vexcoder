//! Issue 502. Messages responses from the 801/803/808 repair controls and seeds 901 and 902 on
//! 3ddbe334. Source is pinned to 598c993d, before the independent fault injections.
//! The interrupted 901 response is tested in isolation, never graded as a repair.
use super::*;
use crate::api::stream::StreamParser;
use crate::app::ModelProtocol;
use crate::net::compression::{Encoding, decompress};
use crate::observability::REQUEST_ID_HEADER;
use crate::runtime::json_handoff::{RuntimeEnvelope, RuntimeSignal};
use crate::state::observations::{Admission, Capture};
use crate::state::{
    ToolStatus,
    ToolStatus::{Cancelled, Complete, Error},
};
use crate::test_support::{ENV_LOCK, EnvRestore, spawn_axum_server};
use futures::StreamExt;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::sync::Mutex;
use std::time::{Duration, Instant};

mod cases;
mod receipt;

const REFUSAL: &str = r#"{"error":{"type":"exceed_context_size_error","message":"exceeds the available context size"}}"#;
const TASK_ID: &str = "recorded-repair";
const LIMIT: Duration = Duration::from_secs(30);

const SCAN: &str = "src/tools/scan.rs";
const PAGES: &str = "src/tools/pages.rs";
const PATCH: &str = "src/tools/operator/patch.rs";
const SUPPORT: [&str; 4] = [
    "AGENTS.md",
    "src/tools/scan_tests.rs",
    "src/tools/pages_tests.rs",
    "src/state/conversation/tools/arguments_tests.rs",
];

#[derive(Deserialize)]
struct Trial {
    task: String,
    responses: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct Fixtures {
    carriage: Trial,
    last_line: Trial,
    boundary: Trial,
    range: Trial,
    long: Trial,
    shutdown: String,
    pub(super) scan_source: String,
    pub(super) pages_source: String,
    pub(super) patch_source: String,
    support: [String; 4],
    long_after: [String; 3],
}

pub(super) async fn fixtures() -> Fixtures {
    decode(include_bytes!(
        "../../../tests/fixtures/runtime_contract/ingress/repairs.json.gz"
    ))
    .await
}

async fn decode<T: serde::de::DeserializeOwned>(bytes: &'static [u8]) -> T {
    let raw = decompress(bytes.into(), Encoding::Gzip).await.unwrap();
    serde_json::from_slice(&raw).unwrap()
}

enum Decision {
    Allow,
    Deny,
    Interrupt,
}

fn change(source: &str, old: &str, new: &str) -> String {
    assert_eq!(source.matches(old).count(), 1);
    source.replace(old, new)
}

struct Run {
    requests: Vec<Value>,
    request_ids: Vec<String>,
    admissions: Vec<Admission>,
    envelopes: Vec<RuntimeEnvelope>,
}

async fn post(router: &axum::Router, route: &str, body: Value) -> Body {
    let response = router
        .clone()
        .oneshot(
            Request::post(route)
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "POST {route}");
    response.into_body()
}

async fn control(router: &axum::Router, route: &str, body: Value) {
    let response = post(router, route, body).await;
    let bytes = to_bytes(response, 1024).await.unwrap();
    let reply: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reply, json!({"ok":true}));
}

async fn replay(
    trial: Trial,
    files: &[(&str, &str, &str)],
    support: &[String; 4],
    decisions: &[(usize, &str, Decision)],
    outcome: &str,
    expected: &[ToolStatus],
) -> Run {
    let started = Instant::now();
    let count = trial.responses.len();
    assert!(!trial.task.is_empty());
    assert!(trial.responses.iter().all(|body| !body.is_empty()));
    let guard = ENV_LOCK.lock().await;
    let _restore = [
        ("VEX_MAX_TOOL_ROUNDS", "40"),
        ("VEX_READ_WORKERS", "1"),
        ("VEX_TOOL_CONFIRM", "0"),
    ]
    .map(|(key, value)| {
        let restore = EnvRestore::capture(&guard, key);
        guard.set_var(key, value);
        restore
    });
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    fs::create_dir(root.join("tests")).unwrap();
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    for (path, text) in SUPPORT.iter().zip(support) {
        write(path, text);
    }
    for &(path, before, _) in files {
        write(path, before);
    }
    let capture = Capture::start(root);
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    let answers = trial.responses.clone();
    let answer = move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
        let id = headers[REQUEST_ID_HEADER].to_str().unwrap().to_owned();
        let mut requests = seen.lock().unwrap();
        let next = answers.get(requests.len()).cloned();
        requests.push((id, body));
        async move {
            let (status, body) = match next {
                Some(error) if error == REFUSAL => (StatusCode::BAD_REQUEST, Body::from(error)),
                Some(sse) => (StatusCode::OK, Body::from(sse)),
                None => (
                    StatusCode::OK,
                    Body::from_stream(futures::stream::pending::<std::io::Result<String>>()),
                ),
            };
            (status, [(CONTENT_TYPE, "text/event-stream")], body)
        }
    };
    let provider = axum::Router::new().route("/model/v1/messages", axum::routing::post(answer));
    let (server, addr) = spawn_axum_server(provider).await;
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    config.api_client.read_profile.context_tokens = Some(8192);
    config.api_client.read_profile.targeted = true;
    config.model_profile.max_tokens = 1024;
    config.model_url = format!("http://{addr}/model");
    config.model_protocol = ModelProtocol::MessagesV1;
    config.notes_path = Some(root.join("notes.md"));
    let router = build_router(config);
    let interrupt = json!({"type":"interrupt","task_id":TASK_ID,"request_id":"stop"});
    let mut decisions = decisions.iter();
    let stop = outcome == "cancelled" && expected.last() == Some(&Error);
    let prepared = Instant::now();
    let pulse = async {
        let submit = json!({"type":"submit_input","task_id":TASK_ID,"request_id":"repair","input":trial.task});
        let mut stream = post(&router, "/v1/pulses", submit).await.into_data_stream();
        let mut parser = StreamParser::new();
        let mut events = Vec::new();
        let mut started_calls = 0;
        let mut last = None;
        let mut pending = None;
        while let Some(chunk) = stream.next().await {
            for e in parser.process(&chunk.unwrap()).unwrap() {
                match &e.signal {
                    RuntimeSignal::ApprovalRequest {
                        scope,
                        tool_name,
                        capability,
                        ..
                    } => {
                        let (turn, tool, action) = decisions.next().expect("extra approval");
                        assert_eq!(scope, "once");
                        assert_eq!(tool_name.as_deref(), Some(*tool));
                        assert_eq!(log.lock().unwrap().len(), *turn);
                        if matches!(action, Decision::Interrupt) {
                            control(&router, "/v1/interrupt", interrupt.clone()).await;
                        } else {
                            let mut reply = json!({"type":"deny_capability","task_id":TASK_ID,"request_id":e.request_id,"capability":capability});
                            if matches!(action, Decision::Allow) {
                                reply["type"] = json!("approve_capability");
                                reply["scope"] = json!(scope);
                            }
                            let expected = (
                                e.request_id.clone(),
                                Some(e.frame_id.clone()),
                                capability.clone(),
                                matches!(action, Decision::Allow),
                            );
                            assert!(pending.replace(expected).is_none());
                            control(&router, "/v1/approve", reply).await;
                        }
                    }
                    RuntimeSignal::ApprovalResolved {
                        capability,
                        scope,
                        approved,
                    } => {
                        assert_eq!(scope, "once");
                        let (id, parent, expected, allow) =
                            pending.take().expect("unexpected resolution");
                        assert_eq!(e.request_id, id);
                        assert_eq!(e.parent_frame_id, parent);
                        assert_eq!((capability, *approved), (&expected, allow));
                    }
                    RuntimeSignal::ToolCallStarted { tool_call_id, .. } => {
                        started_calls += 1;
                        if stop && started_calls == count {
                            last = Some(tool_call_id.clone());
                        }
                    }
                    RuntimeSignal::ToolCallFailed { tool_call_id, .. }
                        if last.as_ref() == Some(tool_call_id) =>
                    {
                        last = None;
                        // Wait for the pending request before interrupting. Every
                        // admitted dispatch must have a corresponding wire capture.
                        while log.lock().unwrap().len() == count {
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                        control(&router, "/v1/interrupt", interrupt.clone()).await;
                    }
                    _ => {}
                }
                events.push(e);
            }
        }
        assert!(pending.is_none());
        parser.finish().unwrap();
        events
    };
    let envelopes = tokio::time::timeout(LIMIT, pulse)
        .await
        .expect("recorded pulse did not close");
    server.abort();
    let checked = Instant::now();
    assert_eq!(decisions.len(), 0, "missing approval");
    for &(path, _, after) in files {
        assert!(
            fs::read(root.join(path)).unwrap() == after.as_bytes(),
            "{path} differs"
        );
    }
    for (path, text) in SUPPORT.iter().zip(support) {
        assert_eq!(fs::read(root.join(path)).unwrap(), text.as_bytes());
    }
    let (request_ids, requests) = std::mem::take(&mut *log.lock().unwrap())
        .into_iter()
        .unzip();
    let run = Run {
        requests,
        request_ids,
        admissions: capture.finish(),
        envelopes,
    };
    assert_eq!(run.requests.len(), count + usize::from(stop));
    assert_eq!(run.requests[0]["messages"][0]["content"], trial.task);
    receipt::validate(&run, &trial.responses, outcome, expected);
    eprintln!(
        "{count} responses, setup {:?}, replay {:?}, validation {:?}",
        prepared - started,
        checked - prepared,
        checked.elapsed()
    );
    run
}
