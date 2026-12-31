use super::readback::{call, patch, scripted};
use super::*;
use serde_json::json;

#[tokio::test]
async fn edit_round_limit_stops_before_validation_or_retry() {
    let lock = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&lock, "VEX_MAX_TOOL_ROUNDS");
    lock.set_var("VEX_MAX_TOOL_ROUNDS", "2");
    for write in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        round::validation(root);
        std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
        let read = |id, offset| call(id, "read_file", json!({"path":"a.rs","offset":offset}));
        let (mut ctx, script) = scripted(
            root,
            vec![
                if write {
                    patch("change", "fn b() {}\n")
                } else {
                    read("first", 1)
                },
                read("second", 2),
                read("third", 3),
                vec![],
            ],
            None,
            true,
        );
        let mut driver = EditLoop::new("limit".into()).with_working_dir(root.into());
        let outcome = driver
            .run(
                "Rename a to b in a.rs.".into(),
                &mut ctx,
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(
            matches!(
                outcome,
                EditLoopOutcome::MaxTurnsReached {
                    limit: EditLimit::ToolRounds(2),
                    last_error: None
                }
            ),
            "{outcome:?}"
        );
        assert_eq!(script.requests.lock().unwrap().len(), 3);
        assert!(driver.last_validation_result().is_none());
        // A write returns feedback in request two. The round limit runs no further check.
        if write {
            let log = std::fs::read_to_string(root.join("checks")).unwrap();
            assert_eq!(log.lines().collect::<Vec<_>>(), ["checked"]);
        } else {
            assert!(!root.join("checks").exists());
        }
    }
}

#[tokio::test]
async fn cancellation_waits_for_active_file_write() {
    use crate::state::StreamBlock;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    round::validation(root);
    std::fs::write(root.join("a.rs"), "original").unwrap();
    let cancel = CancellationToken::new();
    let mut files = crate::tools::ToolOperator::new(root.into());
    let (entered, mut started) = mpsc::unbounded_channel();
    let (release, resume) = std::sync::mpsc::channel();
    let resume = std::sync::Mutex::new(resume);
    files.before_persist = Some(Arc::new(move || {
        entered.send(()).unwrap();
        resume
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
    }));
    let replies = MockApiClient::new(vec![
        patch("active", "approved"),
        patch("later", "unexpected"),
    ]);
    let client = ApiClient::new_mock(Arc::new(replies.clone()));
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(ConversationManager::new(client, files), tx, cancel.clone());
    let mut driver = EditLoop::new("write".into()).with_working_dir(root.into());
    let stop = cancel.clone();
    let mut running = tokio::spawn(async move {
        driver
            .run("Edit a.rs".into(), &mut ctx, &stop)
            .await
            .unwrap()
    });
    while let Some(update) = rx.recv().await {
        if let UiUpdate::ToolApprovalRequest(request) = update {
            request.response_tx.send(true).unwrap();
            break;
        }
    }
    tokio::time::timeout(Duration::from_secs(5), started.recv())
        .await
        .unwrap()
        .unwrap();
    cancel.cancel();
    let early = tokio::time::timeout(Duration::from_millis(100), &mut running).await;
    release.send(()).unwrap();
    assert!(
        early.is_err(),
        "edit returned before the active write settled: {early:?}"
    );
    let outcome = tokio::time::timeout(Duration::from_secs(5), running)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(outcome, EditLoopOutcome::Cancelled);
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "approved"
    );
    assert_eq!(replies.remaining(), 1);
    assert!(!root.join("checks").exists());
    let mut results = Vec::new();
    while let Ok(update) = rx.try_recv() {
        if let UiUpdate::StreamBlockStart {
            block: StreamBlock::ToolResult { is_error, .. },
            ..
        } = update
        {
            results.push(is_error);
        }
    }
    assert_eq!(results, [false]);
}

#[cfg(any(unix, windows))]
#[test]
fn replacement_with_identical_bytes_during_approval_stops_dispatch() {
    use crate::tools::{ToolOperator, pulse_ledger::PulseLedger};
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.rs");
    fs::write(&path, "original").unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let op = ToolOperator::new(dir.path().into());
    let ledger = PulseLedger::default();
    let proposal = PulseLedger::proposal(
        &op,
        "apply_patch",
        &json!({"path":"a.rs","content":"edited"}),
    )
    .unwrap();
    ledger.check_before_dispatch(&op, &proposal).unwrap();

    fs::rename(&path, dir.path().join("previous.rs")).unwrap();
    fs::write(&path, "original").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
    let err = ledger.check_before_dispatch(&op, &proposal).unwrap_err();
    assert!(
        err.to_string().contains("File changed during approval"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
}

#[cfg(unix)]
#[tokio::test]
async fn timeout_stops_without_retry_after_a_failed_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
    std::fs::create_dir(root.join(".vex")).unwrap();
    std::fs::write(
        root.join(".vex/validate.toml"),
        r#"
[[commands]]
label = "ordinary failure"
program = "false"
[[commands]]
label = "slow check"
program = "sleep"
args = ["3"]
timeout_secs = 1
"#,
    )
    .unwrap();
    let (mut ctx, script) = scripted(
        root,
        vec![
            patch("change", "fn b() {}\n"),
            vec![],
            patch("retry", "wrong"),
        ],
        None,
        true,
    );
    let mut driver = EditLoop::new("check".into()).with_working_dir(root.into());
    let error = driver
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(script.requests.lock().unwrap().len(), 2);
    let message = error.to_string();
    assert_eq!(message, "Validation timed out after 1s. Check: slow check.");
    assert!(!message.contains("Exit -1"));
}

#[tokio::test]
async fn unknown_write_stops_the_edit_task_before_validation() {
    use crate::state::StreamBlock;
    use std::time::Duration;
    let lock = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&lock, "VEX_TOOL_TIMEOUT_SECS");
    lock.set_var("VEX_TOOL_TIMEOUT_SECS", "2");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    round::validation(root);
    std::fs::write(root.join("a.rs"), "original").unwrap();
    let mut files = crate::tools::ToolOperator::new(root.into());
    let (release, resume) = std::sync::mpsc::channel();
    let resume = std::sync::Mutex::new(resume);
    files.after_claim = Some(Arc::new(move || {
        let _ = resume.lock().unwrap().recv_timeout(Duration::from_secs(8));
    }));
    let replies = MockApiClient::new(vec![
        patch("held", "approved"),
        patch("later", "unexpected"),
    ]);
    let client = ApiClient::new_mock(Arc::new(replies.clone()));
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let cancel = CancellationToken::new();
    let mut manager = ConversationManager::new(client, files);
    let workspace = manager.set_cancel(cancel.clone());
    let mut ctx = RuntimeContext::new(manager, tx, cancel.clone());
    let mut driver = EditLoop::new("write".into()).with_working_dir(root.into());
    let updates = tokio::spawn(async move {
        let mut results = Vec::new();
        while let Some(update) = rx.recv().await {
            match update {
                UiUpdate::ToolApprovalRequest(request) => request.response_tx.send(true).unwrap(),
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
        results
    });
    let outcome = tokio::time::timeout(
        Duration::from_secs(6),
        driver.run("Edit a.rs".into(), &mut ctx, &cancel),
    )
    .await;
    assert!(workspace.try_write().is_err());
    release.send(()).unwrap();
    drop(ctx);
    let error = outcome.unwrap().unwrap_err().to_string();
    assert!(error.contains("unknown"), "{error}");
    assert_eq!(updates.await.unwrap(), [(error, true)]);
    assert_eq!(replies.remaining(), 1);
    assert!(driver.last_validation_result().is_none());
    assert!(!root.join("checks").exists());
    // Keep the destination closed until the worker finishes replacing it.
    let _turn = tokio::time::timeout(Duration::from_secs(2), workspace.write())
        .await
        .expect("the released write should return the workspace");
    assert_eq!(std::fs::read(root.join("a.rs")).unwrap(), b"approved");
}
