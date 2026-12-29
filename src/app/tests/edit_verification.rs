//! Drive the interactive command and its normal update handler, including persistence.
use super::*;
use crate::runtime::edit_loop::tests::{
    declared_rename,
    readback::{approved_copy, call, patch},
};

use serde_json::json;
use std::time::Duration;

const EXACT: &str = "fn f(){let b=0;use_it(b);}\n";
const PARTIAL: &str = "fn f(){let b=0;use_it(a);}\n";
const WRONG: &str = "fn f(){let b=1;use_it(b);}\n";

async fn run(
    scripted: impl FnOnce(&std::path::Path) -> Vec<Vec<String>>,
    file: &str,
    expected: TaskStatus,
    notice: &str,
) {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    let mut mode = TuiMode::new_with_config(None, config);
    let mut replies = scripted(root);
    replies.push(patch("unexpected", "fn unexpected(){}\n"));
    let script = MockApiClient::new(replies);
    let manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(script.clone())),
        ToolOperator::new(root.into()),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    mode.on_user_input(format!("/edit {input}"), &mut ctx);
    assert!(mode.is_pulse_in_progress());
    let mut outcomes = 0;
    while mode.is_pulse_in_progress() {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if matches!(&update, UiUpdate::EditLoopComplete { .. }) {
            outcomes += 1;
        }
        mode.on_model_update(update, &mut ctx);
        if mode.is_pulse_in_progress() || expected != TaskStatus::Completed {
            assert_ne!(mode.task_doc.info.status, TaskStatus::Completed);
        }
    }
    let history = mode.history_lines().join("\n");
    assert_eq!(outcomes, 1, "{history}");
    assert_eq!(mode.task_doc.info.status, expected, "{history}");
    assert!(history.contains(notice), "{history}");
    assert_eq!(
        history.contains("State synchronized."),
        expected == TaskStatus::Completed,
        "{history}"
    );
    assert_eq!(mode.task_doc.completed_turns.len(), 1);
    let outcome = &mode.task_doc.completed_turns[0].outcome;
    match outcome {
        PulseOutcome::Completed => assert_eq!(expected, TaskStatus::Completed),
        PulseOutcome::Failed { message } => {
            assert_eq!(expected, TaskStatus::Failed);
            assert!(message.contains(notice), "{message}");
        }
        other => panic!("unexpected CLI outcome {other:?}"),
    }
    let saved = TaskState::load(&TaskState::state_dir_from(root), &mode.task_doc.info.id).unwrap();
    assert_eq!(saved.status, expected);
    assert_eq!(script.remaining(), 1, "unexpected request count");
    assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), file);
    if file == EXACT {
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            "checked\n"
        );
    } else {
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn interactive_exact_edit_ends_without_another_request() {
    run(
        |_| vec![patch("exact", EXACT)],
        EXACT,
        TaskStatus::Completed,
        "Validation passed. Exit 0.",
    )
    .await;
}

#[tokio::test]
async fn interactive_repair_finishes_after_a_current_read() {
    run(
        |_| {
            vec![
                patch("partial", PARTIAL),
                vec![],
                call("current", "read_file", json!({"path":"a.rs"})),
                patch("repair", EXACT),
            ]
        },
        EXACT,
        TaskStatus::Completed,
        "Validation passed. Exit 0.",
    )
    .await;
}

#[tokio::test]
async fn interactive_wrong_bytes_stop_with_the_failure() {
    run(
        |root| vec![approved_copy(root, "wrong", WRONG), vec![], vec![], vec![]],
        WRONG,
        TaskStatus::Failed,
        "Check failed 3 times. Change outside the requested rename at a.rs:1.",
    )
    .await;
}
