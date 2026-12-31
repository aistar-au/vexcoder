use super::readback::{call, patch, scripted};
use super::*;
use serde_json::json;

#[tokio::test]
async fn mismatched_edit_returns_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
    validation(root);
    let miss = call(
        "miss",
        "edit_file",
        json!({"path":"a.rs","old_str":"absent","new_str":"b"}),
    );
    let (mut ctx, script) = scripted(
        root,
        vec![
            miss,
            call(
                "missing",
                "edit_file",
                json!({"path":"missing.rs","old_str":"a","new_str":"b"}),
            ),
            patch("fixed", "fn b() {}\n"),
            vec![],
        ],
        None,
        true,
    );
    let outcome = EditLoop::new("repair".into())
        .with_working_dir(root.into())
        .with_max_turns(1)
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::Success { .. }));
    let requests = script.requests.lock().unwrap();
    let result = serde_json::to_value(requests[1].last().unwrap()).unwrap();
    assert_eq!(result["content"][0]["tool_use_id"], "miss");
    assert_eq!(result["content"][0]["is_error"], true);
    assert!(result.to_string().contains("not found"), "{result}");
    let missing = serde_json::to_value(requests[2].last().unwrap()).unwrap();
    assert_eq!(missing["content"][0]["tool_use_id"], "missing");
    assert_eq!(missing["content"][0]["is_error"], true);
    assert!(!root.join("missing.rs").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn b() {}\n"
    );
}

#[cfg(windows)]
pub(super) fn validation(root: &Path) {
    std::fs::create_dir_all(root.join(".vex")).unwrap();
    std::fs::write(
        root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='check'\nprogram='cmd'\nargs=['/C','echo checked>>checks']\n",
    )
    .unwrap();
}

#[cfg(not(windows))]
pub(super) fn validation(root: &Path) {
    std::fs::create_dir_all(root.join(".vex")).unwrap();
    std::fs::write(
        root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='check'\nprogram='sh'\nargs=['-c','echo checked >> checks']\n",
    )
    .unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn approved_command_refreshes_edited_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    validation(root);
    for external in [true, false] {
        let path = root.join("a.rs");
        std::fs::write(&path, "fn f(){let a=0;}\n").unwrap();
        let format = call(
            "format",
            "run_command",
            json!({"command":"sh","args":["-c","echo 'fn f(){let b=0;}' > a.rs"]}),
        );
        let (mut ctx, _) = scripted(
            root,
            vec![
                super::readback::approved_copy(root, "edit", "fn f(){let b = 0;}\n"),
                format,
                vec![],
            ],
            external.then_some("fn unexpected() {}\n"),
            true,
        );
        let mut driver = EditLoop::new("format".into())
            .with_working_dir(root.into())
            .with_max_turns(1);
        let result = driver
            .run(
                policy("a.rs", "a", "b", "function='f'"),
                &mut ctx,
                &CancellationToken::new(),
            )
            .await;
        if external {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("Readback mismatch")
            );
            assert!(!root.join("checks").exists());
            assert_eq!(
                std::fs::read_to_string(path).unwrap(),
                "fn unexpected() {}\n"
            );
        } else {
            assert!(
                matches!(result, Ok(EditLoopOutcome::Success { .. })),
                "{result:?}"
            );
            assert_eq!(driver.native_runs, 2);
            assert_eq!(std::fs::read_to_string(path).unwrap(), "fn f(){let b=0;}\n");
            assert_eq!(
                std::fs::read_to_string(root.join("checks")).unwrap(),
                "checked\n"
            );
        }
    }
}

#[rstest::rstest]
#[tokio::test]
async fn rejected_write_paths_return_tool_errors(
    #[values("write_file", "apply_patch", "rename_file")] tool: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspace");
    std::fs::create_dir(&root).unwrap();
    validation(&root);
    let outside = dir.path().join("outside.rs");
    std::fs::write(&outside, "protected").unwrap();
    std::fs::write(root.join("source.rs"), "unchanged").unwrap();
    std::fs::write(root.join("a.rs"), "original").unwrap();
    let input = if tool == "rename_file" {
        json!({"old_path":"source.rs","new_path":"../outside.rs"})
    } else {
        json!({"path":"../outside.rs","content":"forbidden"})
    };
    let (mut ctx, script) = scripted(
        &root,
        vec![
            call("bad", tool, input),
            patch("fixed", "fn b() {}\n"),
            vec![],
        ],
        None,
        true,
    );
    let result = EditLoop::new("paths".into())
        .with_working_dir(root.clone())
        .with_max_turns(1)
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await;
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "protected");
    assert_eq!(
        std::fs::read_to_string(root.join("source.rs")).unwrap(),
        "unchanged"
    );
    assert!(
        matches!(result, Ok(EditLoopOutcome::Success { .. })),
        "{tool}: {result:?}"
    );
    let requests = script.requests.lock().unwrap();
    let reply = serde_json::to_value(requests[1].last().unwrap()).unwrap();
    assert_eq!(reply["content"][0]["tool_use_id"], "bad");
    assert_eq!(reply["content"][0]["is_error"], true);
    assert!(reply.to_string().contains("outside.rs"), "{reply}");
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn b() {}\n"
    );
}

#[test]
fn approval_and_stale_writes_are_stops() {
    use crate::tools::{ToolOperator, pulse_ledger::PulseLedger};
    let dir = tempfile::tempdir().unwrap();
    let op = ToolOperator::new(dir.path().into());
    let path = dir.path().join("a.rs");
    std::fs::write(&path, "original").unwrap();
    let proposal = || {
        PulseLedger::proposal(
            &op,
            "apply_patch",
            &json!({"path":"a.rs","content":"edited"}),
        )
        .unwrap()
    };
    let mut ledger = PulseLedger::default();
    let first = proposal();
    std::fs::write(&path, "edited").unwrap();
    assert!(
        ledger
            .check_before_dispatch(&op, &first)
            .unwrap_err()
            .to_string()
            .contains("File changed during approval")
    );
    ledger.record(&op, "first", first).unwrap();
    std::fs::write(&path, "external").unwrap();
    assert!(
        ledger
            .check_before_dispatch(&op, &proposal())
            .unwrap_err()
            .to_string()
            .contains("Stale write")
    );
}

#[test]
fn retry_read_belongs_to_the_task() {
    use crate::tools::{ToolOperator, pulse_ledger::PulseLedger};
    let dir = tempfile::tempdir().unwrap();
    let op = ToolOperator::new(dir.path().into());
    let path = dir.path().join("a.rs");
    std::fs::write(&path, "original").unwrap();
    let input = json!({"path":"a.rs"});
    let mut ledger = PulseLedger::default();
    ledger.begin_retry();
    let rendered = op.read_file_range("a.rs", None, None).unwrap();
    ledger.delivered_read(&op, 1, &input, &rendered);
    assert!(rendered.contains("original"));
    assert!(ledger.retry_guard(&op, 1, "apply_patch", &input).is_some());
    assert!(ledger.retry_guard(&op, 2, "apply_patch", &input).is_none());
    std::fs::write(&path, "external change").unwrap();
    assert!(ledger.retry_guard(&op, 2, "apply_patch", &input).is_some());
}

#[cfg(unix)]
#[tokio::test]
async fn validation_runs_once_per_declared_revision() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let input = declared_rename(root);
    std::fs::write(root.join(".vex/validate.toml"),"[[commands]]\nlabel='check'\nprogram='sh'\nargs=['-c','echo checked >> checks && exit 1']\n").unwrap();
    let (mut ctx, script) = scripted(
        root,
        vec![
            patch("fixed", "fn f(){let b=0;use_it(b);}\n"),
            vec![],
            vec![],
            vec![],
        ],
        None,
        true,
    );
    let mut driver = EditLoop::new("repeat".into()).with_working_dir(root.into());
    let outcome = driver
        .run(input, &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::RepeatedFailure { .. }));
    assert_eq!(
        std::fs::read_to_string(root.join("checks")).unwrap(),
        "checked\n"
    );
    let requests = script.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        serde_json::to_string(requests[1].last().unwrap())
            .unwrap()
            .contains("Exit 1.")
    );
}

// Debian b48f13c8, task-edit/1/tx_10_0001 restored the starting text.
// The next edit tried to restore it again.
#[tokio::test]
async fn restored_workspace_supersedes_the_previous_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    validation(root);
    let original = "fn original() {}\n";
    std::fs::write(root.join("a.rs"), original).unwrap();
    let (mut ctx, script) = scripted(
        root,
        vec![
            patch("first", "fn changed() {}\n"),
            patch("restore", original),
            vec![],
        ],
        None,
        true,
    );
    let mut driver = EditLoop::new("repair".into())
        .with_working_dir(root.into())
        .with_max_turns(1);
    let outcome = driver
        .run("Repair a.rs".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    let requests = script.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        matches!(&requests[1].last().unwrap().content, crate::types::Content::Text(s) if s.contains("Validation passed"))
    );
    assert!(
        matches!(&requests[2].last().unwrap().content, crate::types::Content::Text(s) if s.contains("restored the starting") && s.contains("No changes remain"))
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        original
    );
    assert_eq!(
        std::fs::read_to_string(root.join("checks"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert!(matches!(outcome, EditLoopOutcome::MaxTurnsReached { .. }));
}

#[tokio::test]
async fn restored_workspace_requires_every_file_to_match() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    validation(root);
    for path in ["a.rs", "b.rs"] {
        std::fs::write(root.join(path), "fn original() {}\n").unwrap();
    }
    let other = call(
        "second",
        "apply_patch",
        json!({"path":"b.rs","content":"fn changed() {}\n"}),
    );
    let (mut ctx, script) = scripted(
        root,
        vec![
            patch("first", "fn changed() {}\n"),
            other,
            patch("undo", "fn original() {}\n"),
            vec![],
        ],
        None,
        true,
    );
    let outcome = EditLoop::new("repair".into())
        .with_working_dir(root.into())
        .with_max_turns(1)
        .run(
            "Repair both files".into(),
            &mut ctx,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::Success { .. }));
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn original() {}\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("b.rs")).unwrap(),
        "fn changed() {}\n"
    );
    let requests = script.requests.lock().unwrap();
    assert!(
        matches!(&requests[3].last().unwrap().content, crate::types::Content::Text(s) if s.contains("Validation passed"))
    );
}
