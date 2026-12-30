use super::readback::{call, patch};
use super::*;
use crate::{
    state::StreamBlock,
    tools::{ToolOperator, pulse_ledger::PulseLedger},
};
use serde_json::json;
use std::{fs, sync::Mutex, time::Duration};

fn check_last_comparison(task: bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.rs");
    fs::write(&path, "old").unwrap();
    let mut op = ToolOperator::new(dir.path().into());
    let args = json!({"path":"a.rs","content":"new"});
    if task {
        op.approved_writes = Some(Arc::new(
            PulseLedger::proposal(&op, "apply_patch", &args).unwrap(),
        ));
    } else {
        op.approved = op.approval_files("apply_patch", &args).unwrap();
    }
    let pending = op.propose_patch("a.rs", "old", "new").unwrap();
    op.recheck_approval().unwrap();
    let file = path.clone();
    op.before_persist = Some(Arc::new(move || {
        fs::write(&file, "changed after dispatch").unwrap()
    }));
    let reason = op.apply_patch(pending).unwrap_err().to_string();
    assert!(
        reason.contains(if task {
            "changed after approval"
        } else {
            "changed during approval"
        }),
        "{reason}"
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "changed after dispatch");
}

#[test]
fn last_comparison_checks_approved_proposal() {
    check_last_comparison(true)
}
#[test]
fn last_comparison_checks_approval_snapshot() {
    check_last_comparison(false)
}

async fn two_calls(unknown: bool) {
    let lock = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&lock, "VEX_TOOL_TIMEOUT_SECS");
    lock.set_var("VEX_TOOL_TIMEOUT_SECS", "2");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("a.rs");
    fs::write(&path, "original").unwrap();
    round::validation(root);
    let mut op = ToolOperator::new(root.into());
    let (release, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(resume);
    if unknown {
        let file = path.clone();
        op.after_claim = Some(Arc::new(move || {
            // At the deadline the file also differs from the approved bytes.
            fs::write(&file, "external").unwrap();
            let _ = resume.lock().unwrap().recv_timeout(Duration::from_secs(12));
        }));
    }
    let mut reply = patch("first", "approved");
    let second = call(
        "second",
        "write_file",
        json!({"path":"b.rs","content":"later"}),
    );
    reply.splice(
        3..3,
        second[1..3]
            .iter()
            .map(|frame| frame.replace("\"index\":0", "\"index\":1")),
    );
    let script = MockApiClient::new(vec![reply, patch("extra", "unexpected")]);
    let mut manager = ConversationManager::new(ApiClient::new_mock(Arc::new(script.clone())), op);
    let workspace = manager.set_cancel(CancellationToken::new());
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let cancel = CancellationToken::new();
    let mut ctx = RuntimeContext::new(manager, tx, cancel.clone());
    let file = path.clone();
    let observe = tokio::spawn(async move {
        let mut decisions = 0;
        let mut results = Vec::new();
        while let Some(update) = rx.recv().await {
            match update {
                UiUpdate::ToolApprovalRequest(req) => {
                    decisions += 1;
                    if !unknown {
                        fs::write(&file, "external").unwrap();
                    }
                    req.response_tx.send(true).unwrap();
                }
                UiUpdate::StreamBlockStart {
                    block:
                        StreamBlock::ToolResult {
                            output, is_error, ..
                        },
                    ..
                } => results.push((output, is_error)),
                _ => {}
            }
        }
        (decisions, results)
    });
    let mut driver = EditLoop::new("edit".into()).with_working_dir(root.into());
    let outcome = tokio::time::timeout(
        Duration::from_secs(7),
        driver.run("Edit both files".into(), &mut ctx, &cancel),
    )
    .await;
    drop(ctx);
    let (decisions, results) = observe.await.unwrap();
    assert_eq!(decisions, 1);
    assert_eq!(results.len(), 2, "{results:?}");
    let reason = outcome.unwrap().unwrap_err().to_string();
    assert_eq!(results[0], (reason.clone(), true));
    assert_eq!(fs::read_to_string(&path).unwrap(), "external");
    let skipped = if unknown {
        assert!(
            reason.contains("unknown") && !reason.contains("Readback"),
            "{reason}"
        );
        assert!(workspace.try_write().is_err());
        release.send(()).unwrap();
        drop(workspace.write().await);
        assert_eq!(fs::read_to_string(path).unwrap(), "approved");
        "Call skipped because the previous write result is unknown."
    } else {
        assert!(reason.contains("changed during approval"), "{reason}");
        "Call skipped after a write conflict."
    };
    assert_eq!(results[1], (skipped.to_owned(), true));
    assert!(!root.join("b.rs").exists());
    assert_eq!(script.remaining(), 1);
    assert!(driver.last_validation_result().is_none());
    assert!(!root.join("checks").exists());
}

#[tokio::test]
async fn unknown_write_precedes_readback_and_skips_second_call() {
    two_calls(true).await
}
#[tokio::test]
async fn approval_conflict_skips_second_call_after_one_decision() {
    two_calls(false).await
}

#[tokio::test]
async fn edit_cancel_returns_while_an_earlier_write_holds_the_workspace() {
    let lock = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&lock, "VEX_TOOL_TIMEOUT_SECS");
    lock.set_var("VEX_TOOL_TIMEOUT_SECS", "2");
    let dir = tempfile::tempdir().unwrap();
    let op = ToolOperator::new(dir.path().into());
    let script = MockApiClient::new(vec![
        call("queued", "read_file", json!({"path":"a.rs"})),
        patch("extra", "unexpected"),
    ]);
    let mut manager = ConversationManager::new(ApiClient::new_mock(Arc::new(script.clone())), op);
    let workspace = manager.set_cancel(CancellationToken::new());
    let held = workspace.write().await;
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let cancel = CancellationToken::new();
    let mut ctx = RuntimeContext::new(manager, tx, cancel.clone());
    let mut driver = EditLoop::new("edit".into()).with_working_dir(dir.path().into());
    let stop = async {
        while let Some(update) = rx.recv().await {
            if matches!(
                update,
                UiUpdate::StreamBlockStart {
                    block: StreamBlock::ToolCall { .. },
                    ..
                }
            ) {
                tokio::task::yield_now().await;
                cancel.cancel();
                return;
            }
        }
    };
    let run = driver.run("Edit a.rs".into(), &mut ctx, &cancel);
    let (result, ()) =
        tokio::time::timeout(Duration::from_secs(4), async { tokio::join!(run, stop) })
            .await
            .unwrap();
    assert!(
        matches!(result, Ok(EditLoopOutcome::Cancelled)),
        "{result:?}"
    );
    assert_eq!(script.remaining(), 1);
    assert!(workspace.try_read().is_err());
    drop(held);
}
