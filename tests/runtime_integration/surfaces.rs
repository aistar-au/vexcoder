//! What the three surfaces share, and the headless surface.

use super::events::Event;
use super::provider::{Protocol, Provider, Step};
use serde_json::Value;
use std::time::Duration;
use tempfile::TempDir;
use tokio::process::Command;

pub const TASK: &str = "Write out.txt";
pub const LIMIT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq)]
pub enum Cancel {
    Never,
    /// While the call waits for an answer, so it has no result.
    BeforeResult,
    /// The result is there and the next request is open.
    AfterResult,
}

#[derive(Clone)]
pub struct Script {
    pub window: usize,
    pub steps: Vec<Step>,
    pub approve: bool,
    pub cancel: Cancel,
    /// The TUI reads on until it has seen this many errors.
    pub errors: usize,
}

/// The end of a call: `complete`, `error`, `cancelled` or `open`.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub tool: String,
    pub arguments: Value,
    pub end: &'static str,
}

/// What a surface says about the pulse when it is over.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub calls: Option<Vec<Call>>,
    pub changed_files: Vec<String>,
    pub outcome: String,
}

pub struct Run {
    pub events: Vec<Event>,
    pub state: State,
    pub requests: Vec<Value>,
    /// `out.txt` after the pulse.
    pub file: Option<String>,
    /// How often the pulse was reported as failed.
    pub errors: usize,
}

pub struct Workspace {
    pub dir: TempDir,
    home: TempDir,
    pub provider: Provider,
}

impl Workspace {
    pub async fn new(protocol: Protocol, script: &Script) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let provider = Provider::start(protocol, script.window, script.steps.clone()).await;
        std::fs::create_dir(dir.path().join(".vex")).unwrap();
        let config = format!(
            "model_url = \"{}\"\nmodel_name = \"local/default\"\n",
            provider.url
        );
        std::fs::write(dir.path().join(".vex/config.toml"), config).unwrap();
        std::fs::write(dir.path().join("in.txt"), "alpha\nbeta\n").unwrap();
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status();
        assert!(git.await.unwrap().success());
        Self {
            dir,
            home: tempfile::tempdir().unwrap(),
            provider,
        }
    }

    pub fn program(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vex"));
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if name.starts_with("VEX_") || name.contains("PROXY") {
                command.env_remove(&key);
            }
        }
        command
            .current_dir(self.dir.path())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        command
    }

    pub fn finish(&self, events: Vec<Event>, state: State, errors: usize) -> Run {
        Run {
            events,
            state,
            errors,
            requests: self.provider.requests(),
            file: std::fs::read_to_string(self.dir.path().join("out.txt")).ok(),
        }
    }
}

pub struct Headless {
    pub run: Run,
    pub code: Option<i32>,
    pub records: Vec<Value>,
}

/// The program, `vex exec` with JSONL output.
pub async fn headless(protocol: Protocol, script: &Script) -> Headless {
    let space = Workspace::new(protocol, script).await;
    let mut command = space.program();
    if script.approve {
        command.arg("-f");
    }
    command.args(["-p", TASK, "-m", "jsonl", "exec"]);
    let output = tokio::time::timeout(LIMIT, command.output()).await;
    let output = output.expect("headless did not end").unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let records: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let summary = records.last().expect("headless wrote no summary");
    assert_eq!(summary["summary"], true, "{text}");
    let state = State {
        calls: None,
        changed_files: serde_json::from_value(summary["changed_files"].clone()).unwrap(),
        outcome: summary["status"].as_str().unwrap().to_lowercase(),
    };
    Headless {
        run: space.finish(Vec::new(), state, 0),
        code: output.status.code(),
        records,
    }
}

/// Headless has no request that cancels a pulse, only the interrupt signal of the system. Returns
/// what it wrote and its exit status.
#[cfg(unix)]
pub async fn headless_interrupted(protocol: Protocol, script: &Script) -> (String, Option<i32>) {
    let space = Workspace::new(protocol, script).await;
    let mut command = space.program();
    command.args(["-f", "-p", TASK, "-m", "jsonl", "exec"]);
    command.stdout(std::process::Stdio::piped());
    let child = command.spawn().unwrap();
    let start = std::time::Instant::now();
    while space.provider.request_count() < 2 {
        assert!(start.elapsed() < LIMIT, "no second request");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let id = child.id().unwrap().to_string();
    let kill = Command::new("kill").args(["-INT", &id]).status().await;
    assert!(kill.unwrap().success());
    let output = tokio::time::timeout(LIMIT, child.wait_with_output()).await;
    let output = output.expect("headless did not stop").unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (text, output.status.code())
}
