use super::verification::{APIS, EXACT, request, scripted_config, tool_reply};
use super::*;
use crate::app::ModelProtocol;
use crate::app::runtime_tokio::{net::TcpListener, spawn};
use crate::local_api::declared_rename;
use serde_json::json;
mod compact;
mod failures;
mod recorded_919;
mod retry_task;

#[tokio::test]
async fn served_pulse_stops_after_declared_edit() {
    run_declared(true, ModelProtocol::ChatCompat).await;
    run_declared(true, ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn served_empty_suite_never_reports_success() {
    run_declared(false, ModelProtocol::ChatCompat).await;
}

async fn run_declared(verify: bool, protocol: ModelProtocol) {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    if !verify {
        std::fs::write(root.join(".vex/validate.toml"), "commands=[]").unwrap();
    }
    let reply = tool_reply(
        protocol,
        "exact",
        "apply_patch",
        json!({"path":"a.rs","content":EXACT}),
    );
    let (prompts, frames) = scripted(root, protocol, input, vec![reply]).await;
    check_declared(root, verify, &prompts, &frames);
}

async fn scripted(
    root: &std::path::Path,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let expected = replies.len();
    scripted_with_count(root, protocol, input, replies, expected).await
}

async fn scripted_with_count(
    root: &std::path::Path,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
    expected: usize,
) -> (Vec<Value>, Vec<Value>) {
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    scripted_config(config, protocol, input, replies, expected..=expected).await
}
fn check_declared(root: &std::path::Path, verify: bool, prompts: &[Value], frames: &[Value]) {
    assert_eq!(prompts.len(), 1, "extra request after exact edit");
    let user = prompts[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "user")
        .unwrap();
    let content = &user["content"];
    if let Some(blocks) = content.as_array() {
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["text"], "Rename a to b in a.rs.");
    } else {
        assert_eq!(content, "Rename a to b in a.rs.");
    }
    assert!(!prompts[0].to_string().contains("[task]"));
    assert_eq!(
        frames.last().unwrap()["signal"]["status"],
        if verify { "completed" } else { "failed" },
        "{frames:?}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn f(){let b=0;use_it(b);}\n"
    );
    if !verify {
        assert_eq!(
            frames[frames.len() - 2]["signal"]["code"],
            "verification_not_run"
        );
        assert!(!root.join("checks").exists());
        return;
    }
    assert_eq!(
        std::fs::read_to_string(root.join("checks")).unwrap(),
        "checked\n"
    );
}

const BEFORE: &str =
    "fn f(){\nlet a=0;use_it(a);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";
const AFTER: &str =
    "fn f(){\nlet b=0;use_it(b);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";

fn with_missing_name(policy: &str, scope: &str) -> String {
    let both = policy.replace("Rename a to b", "Rename a to b and lost to found");
    format!(
        "{both}\n[[task.bindings]]\nfile='a.rs'\nidentifier='lost'\nreplacement='found'\nscope={{ {scope} }}"
    )
}

const SCOPES: [(&str, &str); 2] = [
    ("function='f'", "function f"),
    ("first=2,last=2,before='fn f(){',after='}'", "lines 2-2"),
];

#[tokio::test]
async fn served_refuses_missing_original_identifier_before_any_request() {
    for protocol in APIS {
        for (scope, label) in SCOPES {
            let workspace = tempfile::tempdir().unwrap();
            let root = workspace.path();
            let policy = with_missing_name(&declared_rename(root), scope);
            std::fs::write(root.join("a.rs"), BEFORE).unwrap();
            let reply = tool_reply(
                protocol,
                "first",
                "apply_patch",
                json!({"path":"a.rs","content":AFTER}),
            );
            let (requests, frames) =
                scripted_with_count(root, protocol, policy, vec![reply], 0).await;
            assert!(requests.is_empty());
            assert_eq!(frames.last().unwrap()["signal"]["status"], "failed");
            let reason = format!("Missing identifier lost in a.rs ({label})");
            assert!(
                frames.iter().any(|e| e["signal"]["message"]
                    .as_str()
                    .is_some_and(|s| s.contains(&reason))),
                "{frames:?}"
            );
            assert!(
                !frames
                    .iter()
                    .any(|e| e["signal"]["type"] == "approval_request")
            );
            assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), BEFORE);
            assert!(!root.join("checks").exists());
        }
    }
}

#[tokio::test]
async fn round_limit_refuses_a_final_write_on_both_protocols() {
    let _lock = crate::test_support::ENV_LOCK.lock().await;
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let before = std::fs::read(root.join("a.rs")).unwrap();
        let mut replies: Vec<_> = (1..=12)
            .map(|offset| {
                tool_reply(
                    protocol,
                    &format!("read-{offset}"),
                    "read_file",
                    json!({"path":"a.rs","offset":offset}),
                )
            })
            .collect();
        replies.push(tool_reply(
            protocol,
            "late",
            "apply_patch",
            json!({"path":"a.rs","content":EXACT}),
        ));
        let (_, frames) = scripted(root, protocol, input, replies).await;
        let signals: Vec<_> = frames.iter().map(|frame| &frame["signal"]).collect();
        assert_eq!(std::fs::read(root.join("a.rs")).unwrap(), before);
        assert!(!signals.iter().any(|s| s["type"] == "approval_request"));
        assert!(
            signals
                .iter()
                .any(|s| s["type"] == "max_turns_reached" && s["max_turns"] == 12),
            "{signals:?}"
        );
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(!root.join("checks").exists());
    }
}
