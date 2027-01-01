//! A client of the local API sees what one decision about a Git change covers.
use super::super::*;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::state::{ConversationManager, ConversationStreamUpdate};
use crate::tools::ToolOperator;
use crate::wire::scoped::{VALID_ENVELOPE, Version};
use serde_json::{Value, json};
use std::sync::Arc;

fn set_version(fixture: &Fixture, version: Version) {
    let mut shared = fixture.shared.lock().unwrap();
    shared.run.normalizer.output.as_mut().unwrap().version = version;
}

async fn approve(fixture: &Fixture, uri: &str, decision: &Value) -> StatusCode {
    let request = Request::post(uri)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(decision.to_string()))
        .unwrap();
    fixture
        .router
        .clone()
        .oneshot(request)
        .await
        .unwrap()
        .status()
}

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

/// The signals of the approval requests for one add and one commit, and the tree made.
async fn requests(version: Version) -> (Vec<Value>, String) {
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
    set_version(&fixture, version);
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
                    let uri = match version {
                        Version::V1 => {
                            crate::wire::validate(&event).unwrap();
                            "/v1/approve"
                        }
                        Version::V2 => {
                            assert!(VALID_ENVELOPE.is_valid(&event), "{event}");
                            "/v2/approve"
                        }
                    };
                    let decision = json!({
                        "type":"approve_capability","task_id":fixture.task_id,"scope":"once",
                        "request_id":event["request_id"],"capability":event["signal"]["capability"]
                    });
                    assert_eq!(approve(&fixture, uri, &decision).await, StatusCode::OK);
                    assert_eq!(fixture.event()["signal"]["type"], "approval_resolved");
                    events.push(event["signal"].clone());
                }
            }
        }
    }
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0]["capability"], "git-add");
    assert_eq!(events[1]["capability"], "git-commit");
    assert_eq!(git(dir, &["log", "-1", "--format=%s"]), "Add two files");
    let left = git(dir, &["status", "--porcelain", "--", "src", "other.txt"]);
    assert_eq!(left, "?? other.txt");
    (events, git(dir, &["rev-parse", "HEAD^{tree}"]))
}

#[tokio::test]
async fn a_v2_git_approval_request_shows_its_paths_tree_and_message() {
    let (events, tree) = requests(Version::V2).await;
    let paths = json!(["src/a b.txt", "src/c.txt"]);
    assert_eq!(events[0]["review"], json!({"paths":paths,"path_count":2}));
    // The commit has the tree that the client was shown.
    assert_eq!(
        events[1]["review"],
        json!({"paths":paths,"path_count":2,"tree":tree,"message":"Add two files"})
    );
}

#[tokio::test]
async fn a_v1_git_approval_request_keeps_its_published_fields() {
    for event in requests(Version::V1).await.0 {
        assert!(event.get("review").is_none(), "{event}");
    }
}

#[tokio::test]
async fn other_approval_requests_have_no_git_review() {
    let mut fixture = Fixture::new().await;
    set_version(&fixture, Version::V2);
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
    let mut event = fixture.event();
    assert!(event["signal"].get("review").is_none());
    assert!(VALID_ENVELOPE.is_valid(&event));
    event["signal"]["review"] = json!({"paths":[],"path_count":0});
    assert!(!VALID_ENVELOPE.is_valid(&event));
}
