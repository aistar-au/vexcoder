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
        assert!(!root.join("checks").exists());
    }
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
