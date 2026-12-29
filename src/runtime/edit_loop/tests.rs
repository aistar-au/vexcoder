use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::runtime::UiUpdate;
use crate::state::ConversationManager;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

fn make_runtime_context() -> (RuntimeContext, mpsc::UnboundedReceiver<UiUpdate>) {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![vec![]])));
    let conversation = ConversationManager::new_mock(client, HashMap::new());
    let (tx, rx) = mpsc::unbounded_channel();
    (
        RuntimeContext::new(conversation, tx, CancellationToken::new()),
        rx,
    )
}

#[tokio::test]
async fn edit_loop_terminates_at_max_turns() {
    let mut edit_loop = EditLoop::new("task-001".to_string()).with_max_turns(1);
    let (mut ctx, _rx) = make_runtime_context();
    let outcome = edit_loop
        .run(
            "edit src/runtime/edit_loop.rs".to_string(),
            &mut ctx,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::MaxTurnsReached { .. }));
}

#[tokio::test]
async fn edit_loop_returns_cancelled_when_token_is_pre_cancelled() {
    let mut edit_loop = EditLoop::new("task-002".to_string());
    let (mut ctx, _rx) = make_runtime_context();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let outcome = edit_loop
        .run(
            "edit src/runtime/edit_loop.rs".to_string(),
            &mut ctx,
            &cancel,
        )
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::Cancelled));
}

fn registry(root: &Path) {
    let dir = root.join(".agents/skills");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("registry.toml"), "[[skills]]\nname='rename'\nversion='1'\nsource='workspace'\npath='rename'\nchecks=[{kind='absent_identifier'},{kind='rename_only'}]").unwrap();
}

fn policy(file: &str, old: &str, new: &str, scope: &str) -> String {
    format!(
        "[task]\nintent='edit'\nskill='rename'\n[[task.bindings]]\nfile='{file}'\nidentifier='{old}'\nreplacement='{new}'\nscope={{ {scope} }}"
    )
}

#[tokio::test]
async fn task_binding_at_admission() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    std::fs::write(root.join("a.rs"), "fn a(){let old=1;}\n").unwrap();
    std::fs::write(root.join("b.rs"), "fn b(){let first=2;}\n").unwrap();
    let a = policy("a.rs", "old", "new", "function='a'");
    let b = policy("b.rs", "first", "last", "function='b'");
    for invalid in [
        a.replace("replacement='new'", ""),
        a.replace("function='a'", "first=1,last=1"),
        a.replace("function='a'", "function='missing'"),
        a.replace("a.rs", "../a.rs"),
        a.replace("[task]", "[task]\nprofile='different'"),
        a.replace("skill='rename'", "skill='unknown'"),
        a.replace("intent='edit'", ""),
    ] {
        let (mut ctx, _rx) = make_runtime_context();
        let mut driver = EditLoop::new("admit".into())
            .with_max_turns(1)
            .with_working_dir(root.into());
        let result = driver
            .run(invalid.clone(), &mut ctx, &CancellationToken::new())
            .await;
        assert!(result.is_err(), "accepted {invalid}");
        assert_eq!(ctx.test_message_count().await, 0);
    }
    for valid in [a, b] {
        let bound = Admission::load(root, &valid).unwrap();
        assert_eq!(bound.skill.as_ref().unwrap().version, "1");
        assert_eq!(bound.skill.as_ref().unwrap().checks.len(), 2);
        assert_eq!(bound.bindings.len(), 1);
        let (mut ctx, _rx) = make_runtime_context();
        let mut driver = EditLoop::new("admit".into())
            .with_max_turns(1)
            .with_working_dir(root.into());
        driver
            .run(valid, &mut ctx, &CancellationToken::new())
            .await
            .unwrap();
        assert!(ctx.test_message_count().await > 0);
    }
}

mod readback;

mod rename;

mod retry;

mod round;

#[cfg(unix)]
pub(crate) fn declared_rename(root: &Path) -> String {
    registry(root);
    round::validation(root);
    std::fs::write(root.join("a.rs"), "fn f(){let a=0;use_it(a);}\n").unwrap();
    policy("a.rs", "a", "b", "function='f'")
}

#[cfg(unix)]
pub(crate) fn queued_edits() -> MockApiClient {
    MockApiClient::new(vec![
        readback::patch("partial", "fn f(){let b=0;use_it(a);}\n"),
        readback::patch("complete", "fn f(){let b=0;use_it(b);}\n"),
        readback::patch("extra", "fn wrong() {}\n"),
        vec![],
    ])
}
