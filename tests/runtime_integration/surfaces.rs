//! What the three surfaces share, and the headless surface.

use super::provider::{Protocol, Provider, Step};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;
use tokio::process::Command;
use vexcoder::runtime::RuntimeEnvelope;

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
    /// The window that the server names. With `None` it does not know the question.
    pub window: Option<usize>,
    /// `context_tokens` in the settings.
    pub setting: Option<usize>,
    /// Without it the settings name only the server, so the protocol has to be found.
    pub path_in_url: bool,
    /// The user has an HTTP hook before and after `write_file`.
    pub http_hooks: bool,
    pub steps: Vec<Step>,
    pub approve: bool,
    pub cancel: Cancel,
}

pub struct Run {
    pub envelopes: Vec<RuntimeEnvelope>,
    pub requests: Vec<Value>,
    /// What the program asked the server about itself.
    pub questions: Vec<String>,
    /// What the HTTP hooks of the user sent.
    pub hooks: Vec<Value>,
    /// `out.txt` after the pulse.
    pub file: Option<String>,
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
        let path = if script.path_in_url {
            protocol.path()
        } else {
            ""
        };
        let mut config = format!(
            "model_url = \"{}{path}\"\nmodel_name = \"local/default\"\n",
            provider.url
        );
        if let Some(tokens) = script.setting {
            config += &format!("context_tokens = {tokens}\n");
        }
        std::fs::write(dir.path().join(".vex/config.toml"), config).unwrap();
        let home = tempfile::tempdir().unwrap();
        if script.http_hooks {
            let hook = |trigger| {
                let url = &provider.url;
                format!(
                    "[[http_hooks]]\ntrigger = \"{trigger}\"\ntool = \"write_file\"\nurl = \"{url}/hook\"\n"
                )
            };
            std::fs::create_dir(home.path().join("vex")).unwrap();
            let user = hook("pre_tool") + &hook("post_tool");
            std::fs::write(home.path().join("vex/config.toml"), user).unwrap();
        }
        std::fs::write(dir.path().join("in.txt"), "alpha\nbeta\n").unwrap();
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status();
        assert!(git.await.unwrap().success());
        Self {
            dir,
            home,
            provider,
        }
    }

    /// The settings of the user, apart from those of the repository.
    pub fn user_config(&self) -> PathBuf {
        self.home.path().join("vex/config.toml")
    }

    pub fn program(&self) -> Command {
        let program = env!("CARGO_BIN_EXE_vex").as_ref();
        clean(program, self.dir.path(), self.home.path())
    }

    pub fn finish(&self, envelopes: Vec<RuntimeEnvelope>) -> Run {
        Run {
            envelopes,
            requests: self.provider.requests(),
            questions: self.provider.questions(),
            hooks: self.provider.hooks(),
            file: std::fs::read_to_string(self.dir.path().join("out.txt")).ok(),
        }
    }
}

/// A program in a folder, with none of the settings of the person who runs the tests.
pub fn clean(program: &Path, folder: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("VEX_") || name.contains("PROXY") {
            command.env_remove(&key);
        }
    }
    command
        .current_dir(folder)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    command
}

pub struct Headless {
    pub run: Run,
    pub code: Option<i32>,
    pub records: Vec<Value>,
}

/// The program, `vex exec` with JSONL output.
pub async fn headless(protocol: Protocol, script: &Script) -> Headless {
    let options: &[&str] = if script.approve { &["-f"] } else { &[] };
    headless_with(protocol, script, options, TASK).await
}

pub async fn headless_with(
    protocol: Protocol,
    script: &Script,
    options: &[&str],
    task: &str,
) -> Headless {
    let space = Workspace::new(protocol, script).await;
    let mut command = space.program();
    command.args(options);
    command.args(["-p", task, "-m", "jsonl", "exec"]);
    let output = tokio::time::timeout(LIMIT, command.output()).await;
    let output = output.expect("headless did not end").unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let records: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    Headless {
        run: space.finish(Vec::new()),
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
