//! Runs one task over the local API and records it. The model server may be a real one or a script.

use super::api::Api;
use super::live_judge::{Scene, Start};
use super::live_relay::{Relay, files};
use super::provider::Protocol;
use super::surfaces::clean;
use regex_lite::Regex;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal};
use vexcoder::state::StreamBlock;

/// What the recorder approves by itself. All other commands are denied.
const PROGRAMS: [&str; 19] = [
    "python3", "python", "cat", "ls", "grep", "sed", "head", "tail", "wc", "find", "echo", "cd",
    "pwd", "diff", "sort", "git", "true", "mkdir", "touch",
];

fn permitted(name: &str, input: &Value) -> bool {
    let line = input["command"].as_str().unwrap_or_default();
    let known = |word: &str| PROGRAMS.contains(&word.rsplit('/').next().unwrap());
    let has_arguments = input["args"]
        .as_array()
        .is_some_and(|args| !args.is_empty());
    if name != "run_command" || (has_arguments && input["shell"] != true) {
        return name != "run_command" || known(line);
    }
    let parts = line.split(['&', '|', ';', '\n']);
    let mut first = parts.filter_map(|part| part.split_whitespace().next());
    first.all(known)
}

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn copy(from: &Path, to: &Path) {
    if !from.is_dir() {
        std::fs::copy(from, to).unwrap();
        return;
    }
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        copy(&entry.path(), &to.join(entry.file_name()));
    }
}

fn git(root: &Path, args: &[&str]) {
    let mut git = Command::new("git");
    git.current_dir(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]);
    let done = git
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

/// The scene asks for the default of 12 and 24 rounds that the source had in the first records.
/// The answer has to stay the same for all of them, so the copy gets the old lines back.
fn as_recorded(root: &Path) {
    for (path, now, then) in [
        (
            "src/state/conversation/history.rs",
            "resolve_max_tool_rounds() -> usize {\n    env_override_usize(\"VEX_MAX_TOOL_ROUNDS\", 24, 2, 64)\n",
            "resolve_max_tool_rounds(is_local_endpoint: bool) -> usize {\n    let default_rounds = if is_local_endpoint { 12 } else { 24 };\n    env_override_usize(\"VEX_MAX_TOOL_ROUNDS\", default_rounds, 2, 64)\n",
        ),
        (
            "src/state/conversation/send_message.rs",
            "resolve_max_tool_rounds()",
            "resolve_max_tool_rounds(self.client.is_local_endpoint())",
        ),
    ] {
        let path = root.join(path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(now).count(), 1, "{path:?}");
        std::fs::write(&path, text.replace(now, then)).unwrap();
    }
}

fn prepare(root: &Path, scene: &Scene) {
    match &scene.files {
        Start::Files(start) => {
            for (path, text) in start {
                std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
                std::fs::write(root.join(path), text).unwrap();
            }
            copy(&repository().join("src/prompts"), &root.join("src/prompts"));
        }
        Start::Source(source) => {
            assert_eq!(source, "source");
            for path in ["src", "Cargo.toml", "README.md"] {
                copy(&repository().join(path), &root.join(path));
            }
            as_recorded(root);
        }
    }
    copy(&repository().join("models"), &root.join("models"));
    let ignored = ".vex\nmodels\nsrc/prompts\n__pycache__\n";
    std::fs::write(root.join(".gitignore"), ignored).unwrap();
    git(root, &["init", "-q"]);
    // Keep the source bytes in the index when a scripted command applies a patch.
    git(root, &["config", "core.autocrlf", "false"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "base"]);
}

fn configure(root: &Path, scene: &Scene, url: &str) {
    let mut profile = "models/local-balanced.toml";
    if let Some(limit) = scene.max_tokens {
        let text = std::fs::read_to_string(root.join(profile)).unwrap();
        let limit = format!("max_tokens = {limit}");
        let text = Regex::new("(?m)^max_tokens = .*$")
            .unwrap()
            .replace(&text, &limit);
        profile = "models/short-answers.toml";
        std::fs::write(root.join(profile), &*text).unwrap();
    }
    std::fs::create_dir(root.join(".vex")).unwrap();
    let config = format!(
        "model_url = \"{url}\"\nmodel_name = \"local/default\"\nmodel_profile = \"{profile}\"\n"
    );
    std::fs::write(root.join(".vex/config.toml"), config).unwrap();
}

/// `server` is the address of the model server. The record has the form of `scenes.py`.
pub async fn record(
    name: &str,
    scene: &Scene,
    protocol: Protocol,
    server: &str,
    program: &Path,
    limit: Duration,
) -> Value {
    let (space, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = space.path();
    prepare(root, scene);
    let before = scene.change.as_ref().map(|change| {
        let text = std::fs::read_to_string(root.join(&change.path)).unwrap();
        assert_eq!(text.matches(&change.from).count(), 1, "{}", change.path);
        text
    });
    let relay = Relay::start(server.into(), protocol, root, scene.fault).await;
    configure(root, scene, &format!("{}{}", relay.url, protocol.path()));
    let mut command = clean(program, root, home.path());
    command.arg("-f").env("PYTHONDONTWRITEBYTECODE", "1");
    let api = Api::start(command).await;
    let start = Instant::now();
    let (mut approvals, mut events) = (Vec::new(), Vec::new());
    let mut last = (String::new(), String::new(), Value::Null);
    let seen = async |envelope: &RuntimeEnvelope| {
        events.push(json!({"at": start.elapsed().as_secs_f64(), "event": envelope}));
        match &envelope.signal {
            RuntimeSignal::TranscriptBlockStart {
                block:
                    StreamBlock::ToolCall {
                        id, name, input, ..
                    },
                ..
            } => last = (id.clone(), name.clone(), input.clone()),
            RuntimeSignal::ApprovalRequest { .. } => {
                let approved = permitted(&last.1, &last.2);
                approvals.push(json!({"call": last.0, "approved": approved}));
                api.decide(envelope, approved).await;
            }
            _ => {}
        }
    };
    api.pulse(&scene.task, limit, seen).await;
    let seconds = start.elapsed().as_secs_f64();
    let now = files(root);
    let text = |name: &String| {
        let text = String::from_utf8_lossy(now.get(name)?);
        // Only the script of the scene `same` writes this file, and Python ends its lines so.
        let by_script = cfg!(windows) && name == "marks.txt";
        Some(match by_script {
            true => text.replace("\r\n", "\n"),
            false => text.into_owned(),
        })
    };
    let changed = relay.changed().into_iter().map(|name| {
        let text: Option<String> = text(&name);
        (name, json!(text))
    });
    let changed: serde_json::Map<String, Value> = changed.collect();
    let test = scene.passes.as_ref().map(|test| {
        let mut run = Command::new(&test[0]);
        run.args(&test[1..])
            .current_dir(root)
            .env("PYTHONDONTWRITEBYTECODE", "1");
        json!({"exit": run.output().unwrap().status.code()})
    });
    let protocol = match protocol {
        Protocol::ChatCompat => "chat",
        Protocol::MessagesV1 => "messages",
    };
    json!({
        "scene": name, "protocol": protocol, "task": scene.task, "seconds": seconds,
        "changed": changed, "start": before, "test_after": test, "approvals": approvals,
        "requests": relay.exchanges(), "events": events
    })
}
