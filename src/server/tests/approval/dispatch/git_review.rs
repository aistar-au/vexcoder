//! A client of the local API sees what one decision about a Git change covers.
use super::super::{Fixture, LocalApiMode, StatusCode};
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::state::{ConversationManager, ConversationStreamUpdate};
use crate::tools::ToolOperator;
use serde_json::{Value, json};
use std::sync::Arc;

fn git(root: &std::path::Path, args: &[&str]) -> String {
    String::from_utf8(crate::git::run(root, args).unwrap())
        .unwrap()
        .trim()
        .to_owned()
}

fn caller(root: &std::path::Path, calls: &[(&str, Value)]) -> ConversationManager {
    let reply = |delta: Value, finish: &str| {
        let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        vec![format!("data: {chunk}\n\ndata: [DONE]\n\n")]
    };
    let mut replies: Vec<_> = calls
        .iter()
        .enumerate()
        .map(|(at, (name, input))| {
            let call = json!({"index":0,"id":format!("call_{at}"),"type":"function","function":{
                "name":name,"arguments":input.to_string()
            }});
            reply(json!({"tool_calls":[call]}), "tool_calls")
        })
        .collect();
    replies.push(reply(json!({"content":"end"}), "stop"));
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(replies)));
    ConversationManager::new(client, ToolOperator::new(root.into()))
}

#[tokio::test]
async fn a_git_approval_request_shows_its_paths_tree_and_message() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    git(dir, &["init", "-q"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::create_dir(dir.join("src")).unwrap();
    for name in ["src/a b.txt", "src/c.txt", "other.txt"] {
        std::fs::write(dir.join(name), "one\n").unwrap();
    }
    let calls = [
        ("git_add", json!({"path":"src"})),
        ("git_commit", json!({"message":"Add two files"})),
    ];
    let mut task = caller(dir, &calls);
    let mut fixture = Fixture::new().await;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut events = Vec::new();
    {
        let turn = task.send_message("Stage src and commit it".into(), Some(&tx));
        tokio::pin!(turn);
        loop {
            tokio::select! {
                result = &mut turn => { result.unwrap(); break; }
                Some(update) = rx.recv() => {
                    let ConversationStreamUpdate::ToolApprovalRequest(mut request) = update else {
                        continue;
                    };
                    // The fixture records no tool calls, so the request has no parent frame.
                    request.call_id = None;
                    LocalApiMode::request_approval(&mut fixture.shared.lock().unwrap(), request);
                    let event = fixture.event();
                    crate::wire::validate(&event).unwrap();
                    let decision = json!({
                        "type":"approve_capability","task_id":fixture.task_id,"scope":"once",
                        "request_id":event["request_id"],"capability":event["signal"]["capability"]
                    });
                    assert_eq!(fixture.post(&decision).await.0, StatusCode::OK);
                    assert_eq!(fixture.event()["signal"]["type"], "approval_resolved");
                    events.push(event["signal"].clone());
                }
            }
        }
    }
    let paths = json!(["src/a b.txt", "src/c.txt"]);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0]["capability"], "git-add");
    assert_eq!(events[0]["review"], json!({"paths":paths,"path_count":2}));
    assert_eq!(events[1]["capability"], "git-commit");
    // The commit has the tree that the client was shown.
    let tree = git(dir, &["rev-parse", "HEAD^{tree}"]);
    assert_eq!(
        events[1]["review"],
        json!({"paths":paths,"path_count":2,"tree":tree,"message":"Add two files"})
    );
    assert_eq!(git(dir, &["log", "-1", "--format=%s"]), "Add two files");
    let left = git(dir, &["status", "--porcelain", "--", "src", "other.txt"]);
    assert_eq!(left, "?? other.txt");
}

#[tokio::test]
async fn other_approval_requests_have_no_git_review() {
    let mut fixture = Fixture::new().await;
    let (response_tx, _answer) = tokio::sync::oneshot::channel();
    let request = crate::state::ToolApprovalRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        call_id: None,
        tool_name: "apply_patch".into(),
        input_preview: "{}".into(),
        review: None,
        response_tx,
    };
    LocalApiMode::request_approval(&mut fixture.shared.lock().unwrap(), request);
    assert!(fixture.event()["signal"].get("review").is_none());
}
