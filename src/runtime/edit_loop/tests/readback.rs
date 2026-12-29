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
    call(id, "run_command", copy_input(root, id, text))
}

pub(crate) fn copy_input(root: &Path, id: &str, text: &str) -> serde_json::Value {
    let file = format!("{id}.txt");
    std::fs::write(root.join(&file), text).unwrap();
    #[cfg(windows)]
    let input = json!({"command":"cmd","args":["/C","copy","/Y","/B",file,"a.rs"]});
    #[cfg(not(windows))]
    let input = json!({"command":"cp","args":[file,"a.rs"]});
    input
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
    let (tx, mut rx) = mpsc::unbounded_channel();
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
