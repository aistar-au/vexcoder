use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::runtime::UiUpdate;
use crate::state::ConversationManager;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

fn make_runtime_context() -> (RuntimeContext, crate::runtime::inbox::Receiver) {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![vec![]])));
    let conversation = ConversationManager::new_mock(client, HashMap::new());
    let (tx, rx) = crate::runtime::inbox::channel();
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
        "[task]\nintent='edit'\nskill='rename'\ninstruction='Rename {old} to {new} in {file}.'\n[[task.bindings]]\nfile='{file}'\nidentifier='{old}'\nreplacement='{new}'\nscope={{ {scope} }}"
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

pub(crate) mod readback;

mod ordered;
mod rename;

mod retry;

mod round;

pub(crate) fn declared_rename(root: &Path) -> String {
    registry(root);
    round::validation(root);
    std::fs::write(root.join("a.rs"), "fn f(){let a=0;use_it(a);}\n").unwrap();
    policy("a.rs", "a", "b", "function='f'")
}

#[cfg(unix)]
pub(crate) fn queued_edits() -> Arc<readback::Script> {
    Arc::new(readback::Script {
        requests: Default::default(),
        overwrite: None,
        inner: MockApiClient::new(vec![
            readback::patch("partial", "fn f(){let b=0;use_it(a);}\n"),
            readback::patch("complete", "fn f(){let b=0;use_it(b);}\n"),
            readback::patch("extra", "fn wrong() {}\n"),
            vec![],
        ]),
    })
}

#[tokio::test]
async fn instruction_names_every_binding_before_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    std::fs::write(root.join("a.rs"), "fn f(){let old=0;}").unwrap();
    std::fs::write(root.join("b.rs"), "fn g(){let first=0;}").unwrap();
    let task = policy("a.rs", "old", "new", "function='f'");
    let line = "instruction='Rename old to new in a.rs.'";
    let two = format!(
        "{task}\n[[task.bindings]]\nfile='b.rs'\nidentifier='first'\nreplacement='last'\nscope={{function='g'}}"
    );
    for invalid in [
        task.replace(line, ""),
        task.replace(line, "instruction='   '"),
        task.replace(line, "instruction='Rename old to new in data.rs.'"),
        task.replace(line, "instruction='Rename old to new in other/a.rs.'"),
        task.replace(line, "instruction='Rename old to new in a.rs.bak.'"),
        task.replace(line, "instruction='Rename older to new in a.rs.'"),
        task.replace(line, "instruction='Rename old to new_value in a.rs.'"),
        two.clone(),
        two.replace("in a.rs.", "in a.rs. Rename first in b.rs."),
    ] {
        let (mut ctx, script) = readback::scripted(root, vec![vec![]], None, true);
        let result = EditLoop::new("instruction".into())
            .with_working_dir(root.into())
            .with_max_turns(1)
            .run(invalid.clone(), &mut ctx, &CancellationToken::new())
            .await;
        assert!(result.is_err(), "{invalid}");
        assert!(script.requests.lock().unwrap().is_empty());
    }
    let instruction = "  Rename `old` to new in a.rs. Rename first to last in b.rs.  ";
    let valid = two.replace(line, &format!("instruction='{instruction}'"));
    let (mut ctx, script) = readback::scripted(root, vec![vec![], vec![]], None, true);
    EditLoop::new("two".into())
        .with_working_dir(root.into())
        .with_max_turns(2)
        .run(valid, &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    let requests = script.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        serde_json::to_value(requests[0].last().unwrap()).unwrap()["content"],
        instruction
    );
    assert!(
        !serde_json::to_string(&*requests)
            .unwrap()
            .contains("[task]")
    );
}

mod approval;
mod stops;

#[test]
fn declared_rename_requires_both_checks() {
    use crate::skills::SkillsRegistry;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    let file = root.join(".agents/skills/registry.toml");
    let legacy = "[[skills]]\nname='local'\nversion='1'\nsource='workspace'\npath='local'\n";
    std::fs::write(root.join("a.rs"), "fn f(){let a=0;}").unwrap();
    let task = policy("a.rs", "a", "b", "function='f'").replace("skill='rename'", "skill='local'");
    for kinds in [
        "",
        "checks=[{kind='absent_identifier'}]",
        "checks=[{kind='rename_only'}]",
        "checks=[{kind='rename_only'},{kind='rename_only'}]",
    ] {
        std::fs::write(&file, format!("{legacy}{kinds}")).unwrap();
        let registry = SkillsRegistry::load(root).unwrap();
        if kinds.is_empty() {
            assert!(registry.skills[0].checks.is_empty());
            let unbound = task.split("[[task.bindings]]").next().unwrap();
            assert_eq!(
                Admission::load(root, unbound).unwrap().description(),
                "This task uses the default verification policy."
            );
        }
        let Err(error) = Admission::load(root, &task) else {
            panic!("Incomplete rename admitted with {kinds:?}");
        };
        assert!(
            error.to_string().contains("absent_identifier")
                && error.to_string().contains("rename_only")
        );
    }
    std::fs::write(
        file,
        format!("{legacy}checks=[{{kind='rename_only'}},{{kind='absent_identifier'}}]"),
    )
    .unwrap();
    assert!(Admission::load(root, &task).is_ok());
}

#[cfg(unix)]
pub(crate) fn limited_edits() -> Arc<readback::Script> {
    let read = |id, offset| {
        readback::call(
            id,
            "read_file",
            serde_json::json!({"path":"a.rs","offset":offset}),
        )
    };
    Arc::new(readback::Script {
        requests: Default::default(),
        overwrite: None,
        inner: MockApiClient::new(vec![
            readback::patch("partial", "fn f(){let b=0;use_it(a);}\n"),
            vec![],
            read("first", 1),
            read("second", 2),
            read("third", 3),
            readback::patch("extra", "fn wrong() {}\n"),
        ]),
    })
}

mod combined;
mod handoff;

#[tokio::test]
async fn skill_without_check_kinds_records_not_declared() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    let path = root.join(".agents/skills/registry.toml");
    let legacy = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, legacy.split_once("checks=").unwrap().0).unwrap();
    let task = "[task]\nintent='edit'\nskill='rename'\ninstruction='Update a.rs.'";
    let (mut ctx, mut rx) = make_runtime_context();
    EditLoop::new("legacy".into())
        .with_max_turns(1)
        .with_working_dir(root.into())
        .run(task.into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    let mut lines = Vec::new();
    while let Ok(update) = rx.try_recv() {
        if let UiUpdate::TranscriptLine(line) = update {
            lines.push(line);
        }
    }
    assert!(
        lines
            .iter()
            .any(|line| line == "Skill checks not declared."),
        "{lines:?}"
    );
}
