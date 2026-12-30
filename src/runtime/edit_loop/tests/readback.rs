use super::*;
use crate::api::client::MockStreamProducer;
use crate::runtime::backend::SignalStream;
use crate::types::ApiMessage;
use serde_json::json;
use std::sync::Mutex;

pub(crate) struct Script {
    pub(super) inner: MockApiClient,
    pub requests: Mutex<Vec<Vec<ApiMessage>>>,
    pub(super) overwrite: Option<(PathBuf, String)>,
}

impl MockStreamProducer for Script {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> Result<SignalStream> {
        let mut requests = self.requests.lock().unwrap();
        requests.push(messages.to_vec());
        if requests.len() == 2
            && let Some((path, content)) = &self.overwrite
        {
            std::fs::write(path, content)?;
        }
        self.inner.create_mock_stream(messages)
    }
}

pub(crate) fn call(id: &str, name: &str, input: serde_json::Value) -> Vec<String> {
    [
        json!({"type":"message_start","message":{"id":id,"type":"message","role":"assistant","model":"mock","content":[],"usage":{"input_tokens":1,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":id,"name":name,"input":input}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":1}}),
        json!({"type":"message_stop"}),
    ].into_iter().map(|v|format!("event: {}\ndata: {v}",v["type"].as_str().unwrap())).collect()
}

pub(crate) fn patch(id: &str, text: &str) -> Vec<String> {
    call(id, "apply_patch", json!({"path":"a.rs","content":text}))
}

// Exercise readback independently of the direct write proposal check.
pub(crate) fn approved_copy(root: &Path, id: &str, text: &str) -> Vec<String> {
    let file = format!("{id}.txt");
    std::fs::write(root.join(&file), text).unwrap();
    #[cfg(windows)]
    let input = json!({"command":"cmd","args":["/C","copy","/Y","/B",file,"a.rs"]});
    #[cfg(not(windows))]
    let input = json!({"command":"cp","args":[file,"a.rs"]});
    call(id, "run_command", input)
}

pub(super) fn scripted(
    root: &Path,
    responses: Vec<Vec<String>>,
    overwrite: Option<&str>,
    approve: bool,
) -> (RuntimeContext, Arc<Script>) {
    scripted_with_profile(root, responses, overwrite, approve, Default::default())
}

pub(super) fn scripted_with_profile(
    root: &Path,
    responses: Vec<Vec<String>>,
    overwrite: Option<&str>,
    approve: bool,
    profile: crate::config::ReadProfile,
) -> (RuntimeContext, Arc<Script>) {
    let script = Arc::new(Script {
        inner: MockApiClient::new(responses),
        requests: Mutex::default(),
        overwrite: overwrite.map(|s| (root.join("a.rs"), s.to_string())),
    });
    let manager = ConversationManager::new(
        ApiClient::new_mock(script.clone()).with_read_profile(profile),
        crate::tools::ToolOperator::new(root.into()),
    );
    let (tx, mut rx) = crate::runtime::inbox::channel();
    tokio::spawn(async move {
        while let Some(update) = rx.recv().await {
            if let UiUpdate::ToolApprovalRequest(request) = update {
                let _ = request.response_tx.send(approve);
            }
        }
    });
    (
        RuntimeContext::new(manager, tx, CancellationToken::new()),
        script,
    )
}

#[tokio::test]
async fn verified_mutation_requires_readback() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = "fn old() {}\n";
    let intended = "fn new() {}\n";
    let mut successes = Vec::new();
    for (responses, overwrite) in [
        (vec![vec![]], None),
        (vec![patch("noop", original), vec![]], None),
        (
            vec![patch("mismatch", intended), vec![]],
            Some("fn wrong() {}\n"),
        ),
        (
            vec![patch("revert", intended), patch("undo", original), vec![]],
            None,
        ),
        (vec![patch("exact", intended), vec![], vec![]], None),
    ] {
        std::fs::write(root.join("a.rs"), original).unwrap();
        let (mut ctx, script) = scripted(root, responses, overwrite, true);
        let mut driver = EditLoop::new("proof".into())
            .with_working_dir(root.into())
            .with_max_turns(1);
        let result = driver
            .run("Rename".into(), &mut ctx, &CancellationToken::new())
            .await;
        assert!(!matches!(result, Ok(EditLoopOutcome::Success { .. })));
        let success = matches!(result, Ok(EditLoopOutcome::FinishedUnverified));
        successes.push(success);
        if overwrite.is_some() {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("Readback mismatch")
            );
            assert!(driver.last_validation_result().is_none());
            assert_eq!((driver.native_runs, driver.processes), (0, 0));
        }
        if success && std::fs::read_to_string(root.join("a.rs")).unwrap() == intended {
            assert_eq!(script.requests.lock().unwrap().len(), 2);
            let mut fresh = EditLoop::new("fresh".into())
                .with_working_dir(root.into())
                .with_max_turns(1);
            assert!(!matches!(
                fresh
                    .run("Another".into(), &mut ctx, &CancellationToken::new())
                    .await,
                Ok(EditLoopOutcome::FinishedUnverified | EditLoopOutcome::Success { .. })
            ));
        }
    }
    assert_eq!(successes, [false, false, false, false, true]);
}

#[cfg(unix)]
async fn assert_failed_readback(reply: Vec<String>, external: bool, reason: &str) {
    use crate::state::StreamBlock;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let input = declared_rename(root);
    let mut responses = Vec::new();
    if external {
        responses.push(call("inspect", "read_file", json!({"path":"a.rs"})));
    }
    responses.push(reply);
    responses.push(patch("later", "unexpected"));
    let script = Arc::new(Script {
        requests: Default::default(),
        overwrite: external.then(|| (root.join("a.rs"), "external".into())),
        inner: MockApiClient::new(responses),
    });
    let manager = ConversationManager::new(
        ApiClient::new_mock(script.clone()),
        crate::tools::ToolOperator::new(root.into()),
    );
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    let listener = tokio::spawn(async move {
        let mut calls = Vec::new();
        let mut results = Vec::new();
        while let Some(update) = rx.recv().await {
            match update {
                UiUpdate::ToolApprovalRequest(req) => req.response_tx.send(true).unwrap(),
                UiUpdate::StreamBlockStart {
                    block:
                        StreamBlock::ToolCall {
                            id,
                            name,
                            status: crate::state::ToolStatus::Pending,
                            ..
                        },
                    ..
                } if name != "read_file" => calls.push(id),
                UiUpdate::StreamBlockStart {
                    block:
                        StreamBlock::ToolResult {
                            tool_call_id,
                            is_error,
                            output,
                            ..
                        },
                    ..
                } if calls.contains(&tool_call_id) => {
                    results.push((tool_call_id, is_error, output))
                }
                _ => {}
            }
        }
        (calls, results)
    });
    let error = EditLoop::new("readback".into())
        .with_working_dir(root.into())
        .run(input, &mut ctx, &CancellationToken::new())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains(reason), "{error}");
    let status = ctx.test_task_status().await;
    drop(ctx);
    let (calls, results) = listener.await.unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(results, vec![(calls[0].clone(), true, error)]);
    assert_eq!(status, crate::runtime::task_state::TaskStatus::Failed);
    assert_eq!(script.inner.remaining(), 1);
    assert!(!root.join("checks").exists());
    if external {
        assert!(!root.join("ran").exists());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn readback_failure_closes_the_call_before_a_command() {
    assert_failed_readback(
        call(
            "change",
            "run_command",
            json!({"command":"sh","args":["-c","echo ran > ran"]}),
        ),
        true,
        "Unrecorded change to a.rs",
    )
    .await;
}

#[cfg(unix)]
#[tokio::test]
async fn readback_failure_closes_the_call_after_a_command() {
    assert_failed_readback(
        call(
            "change",
            "run_command",
            json!({"command":"sh","args":["-c","mv a.rs saved && mkdir a.rs"]}),
        ),
        false,
        "got a directory: a.rs",
    )
    .await;
}

#[cfg(unix)]
#[tokio::test]
async fn readback_failure_closes_the_call_after_a_patch() {
    assert_failed_readback(
        call(
            "change",
            "apply_patch",
            json!({"path":"other.rs","content":"outside the task\n"}),
        ),
        false,
        "Unexpected or stale edit to other.rs",
    )
    .await;
}
