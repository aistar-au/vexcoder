//! Issue 502. Messages responses from the 801/803/808 repair controls and seeds 901 and 902 on
//! 3ddbe334. Source is pinned to 598c993d, before the independent fault injections.
//! The interrupted 901 response is tested in isolation, never graded as a repair.
use super::api::{Api, TASK_ID};
use super::surfaces::{LIMIT, Workspace};
use super::*;
use async_compression::tokio::bufread::GzipDecoder;
use serde::Deserialize;
use std::fs;
use std::time::Instant;
use tokio::io::AsyncReadExt;
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal};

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
struct Fixtures {
    carriage: Trial,
    last_line: Trial,
    boundary: Trial,
    range: Trial,
    long: Trial,
    shutdown: String,
    scan_source: String,
    pages_source: String,
    patch_source: String,
    support: [String; 4],
    long_after: [String; 3],
}

async fn fixtures() -> Fixtures {
    decode(include_bytes!(
        "../fixtures/runtime_contract/ingress/repairs.json.gz"
    ))
    .await
}

async fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> T {
    let mut raw = Vec::new();
    GzipDecoder::new(bytes).read_to_end(&mut raw).await.unwrap();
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
    let mut steps: Vec<_> = trial.responses.into_iter().map(Step::Recorded).collect();
    let stop = outcome == "cancelled" && expected.last() == Some(&Error);

    if stop {
        steps.push(Step::Silent);
    }
    let mut scenario = script(steps);
    scenario.window = Some(8192);
    let space = Workspace::new(Protocol::MessagesV1, &scenario).await;
    let root = space.dir.path();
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
    let mut cmd = space.program();
    cmd.env("VEX_TOOLS", "targeted")
        .env("VEX_CONTEXT_TOKENS", "8192")
        .env("VEX_MAX_TOOL_ROUNDS", "40")
        .env("VEX_READ_WORKERS", "1");
    let api = Api::start(cmd).await;
    let interrupt = json!({"type":"interrupt","task_id":TASK_ID,"request_id":"stop"});
    let mut answers = decisions.iter();
    let mut started_calls = 0;
    let seen = async |e: &RuntimeEnvelope| match &e.signal {
        RuntimeSignal::ApprovalRequest {
            scope, tool_name, ..
        } => {
            let (turn, tool, action) = answers.next().expect("extra approval");
            assert_eq!(scope, "once");
            assert_eq!(tool_name.as_deref(), Some(*tool));
            assert_eq!(space.provider.request_count(), *turn);
            match action {
                Decision::Allow => api.decide(e, true).await,
                Decision::Deny => api.decide(e, false).await,
                Decision::Interrupt => drop(api.post("interrupt", &interrupt).await),
            }
        }
        RuntimeSignal::ToolCallStarted { .. } => started_calls += 1,
        RuntimeSignal::ToolCallFailed { .. } if stop && started_calls == count => {
            drop(api.post("interrupt", &interrupt).await);
        }
        _ => {}
    };
    let prepared = Instant::now();
    let events = tokio::time::timeout(LIMIT, api.pulse(&trial.task, LIMIT, seen))
        .await
        .unwrap();
    let checked = Instant::now();
    api.stop().await;
    let validated = Instant::now();
    assert_eq!(answers.len(), 0, "missing approval");
    for &(path, _, after) in files {
        assert!(
            fs::read(root.join(path)).unwrap() == after.as_bytes(),
            "{path} differs"
        );
    }
    for (path, text) in SUPPORT.iter().zip(support) {
        assert_eq!(fs::read(root.join(path)).unwrap(), text.as_bytes());
    }
    let run = space.finish(events);
    assert_eq!(run.requests[0]["messages"][0]["content"], trial.task);
    assert!(
        (count..=count + usize::from(stop)).contains(&run.requests.len()),
        "{} requests instead of {count}",
        run.requests.len()
    );
    repair_receipt::validate(&run, outcome, expected);
    eprintln!(
        "{count} responses, setup {:?}, replay {:?}, validation {:?}",
        prepared - started,
        checked - prepared,
        validated.elapsed()
    );
    run
}

#[path = "repair_cases.rs"]
mod cases;
