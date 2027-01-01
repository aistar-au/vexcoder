//! Git in a session whose folder is a leased worktree, beside an ordinary session.
use super::*;
use crate::git::{GitRequest, GitSandbox};
#[cfg(target_os = "macos")]
use crate::runtime::SandboxKind;
use crate::runtime::{WorktreeLease, WorktreeLeaseManager};
use crate::test_support::git::{init_repo, run as fixture};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::process::{Child, Command};

/// Starts Git as asked and records which lease, folder and operation it got.
#[derive(Default)]
struct Recorder(Mutex<Vec<(String, std::path::PathBuf, String)>>);

impl GitSandbox for Recorder {
    fn supports_process_tree(&self, _: &GitRequest<'_>) -> bool {
        true
    }
    fn spawn(&self, request: &GitRequest<'_>, mut command: Command) -> Result<Child> {
        let operation = request
            .argv
            .iter()
            .find(|arg| *arg != "--literal-pathspecs");
        self.0.lock().unwrap().push((
            request.lease.task_id.clone(),
            request.cwd.into(),
            operation.unwrap().to_string_lossy().into_owned(),
        ));
        Ok(command.spawn()?)
    }
}

impl Recorder {
    fn operations(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|call| call.2.clone())
            .collect()
    }
}

struct Delegation {
    repo: tempfile::TempDir,
    manager: WorktreeLeaseManager,
    own: WorktreeLease,
    other: WorktreeLease,
}

/// One repository with two leased worktrees, laid out as delegation lays them out.
fn delegation() -> Delegation {
    let repo = tempfile::tempdir().unwrap();
    init_repo(repo.path());
    let manager = WorktreeLeaseManager::new(repo.path(), repo.path().join(".vex/state"));
    let base = manager.base_oid().unwrap();
    let lease = |task| manager.lease_for_task(task, None, "worker", &base).unwrap();
    let (own, other) = (lease("own"), lease("other"));
    for lease in [&own, &other] {
        std::fs::write(lease.path.join("tracked.txt"), "changed\n").unwrap();
    }
    Delegation {
        repo,
        manager,
        own,
        other,
    }
}

impl Delegation {
    /// Git processes started in any of the three folders.
    fn started(&self) -> usize {
        let repo = dunce::canonicalize(self.repo.path()).unwrap();
        [&repo, &self.own.path, &self.other.path]
            .map(|folder| git::started(folder))
            .iter()
            .sum()
    }

    /// Rewrites one field of the saved lease of `own`.
    fn record(&self, field: &str, value: Value) {
        let path = self.repo.path().join(".vex/state/worktree-leases/own.json");
        let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        record[field] = value;
        std::fs::write(path, record.to_string()).unwrap();
    }
}

/// Every Git tool call a session can make, with the text of each refusal.
fn every_call(operator: &ToolOperator) -> Vec<String> {
    let review = |name, input| operator.review_git(name, &input).map(drop);
    [
        operator.git_status(true, None).map(drop),
        operator.git_diff(false, None).map(drop),
        operator.git_log(3).map(drop),
        operator.git_show("HEAD").map(drop),
        review("git_add", json!({"path":"tracked.txt"})),
        review("git_commit", json!({"message":"Change"})),
    ]
    .map(|result| result.map_or_else(|error| format!("{error:#}"), |()| "ran".into()))
    .into()
}

#[track_caller]
fn all_refused(delegation: &Delegation, operator: &ToolOperator, about: &str) {
    let before = delegation.started();
    for answer in every_call(operator) {
        assert!(answer.contains(about), "{answer}");
    }
    assert_eq!(delegation.started(), before, "a Git process started");
}

#[test]
fn a_delegated_session_without_an_os_sandbox_starts_no_git() {
    let delegation = delegation();
    let operator = ToolOperator::new(delegation.own.path.clone());

    all_refused(&delegation, &operator, "sandbox");
}

#[test]
fn a_lease_that_changed_after_the_session_began_starts_no_git() {
    for (field, value) in [
        ("lifecycle", json!("Releasing")),
        ("lease_id", json!("00000000-0000-4000-8000-000000000000")),
        ("owner_id", json!("another")),
    ] {
        let delegation = delegation();
        let operator = ToolOperator::new(delegation.own.path.clone());
        delegation.record(field, value);

        all_refused(&delegation, &operator, "lease");
    }
}

#[test]
fn a_released_worktree_starts_no_git() {
    let delegation = delegation();
    let operator = ToolOperator::new(delegation.own.path.clone());
    fixture(&delegation.own.path, &["checkout", "--", "tracked.txt"]);
    delegation.manager.release("own").unwrap();

    all_refused(&delegation, &operator, "lease");
}

#[test]
fn a_lease_saved_for_another_worktree_starts_no_git() {
    let delegation = delegation();
    delegation.record("path", json!(delegation.other.path));
    let operator = ToolOperator::new(delegation.own.path.clone());

    all_refused(&delegation, &operator, "lease");
}

#[test]
fn an_ordinary_session_stages_and_commits_as_before() {
    let repo = tempfile::tempdir().unwrap();
    init_repo(repo.path());
    std::fs::write(repo.path().join("tracked.txt"), "changed\n").unwrap();
    let mut operator = ToolOperator::new(repo.path().into());
    assert!(
        operator
            .git_status(true, None)
            .unwrap()
            .contains("tracked.txt")
    );
    let add = operator.review_git("git_add", &json!({"path":"tracked.txt"}));
    operator.git_review = add.unwrap().map(std::sync::Arc::new);
    operator.reviewed_add("tracked.txt").unwrap();
    let commit = operator.review_git("git_commit", &json!({"message":"Change"}));
    operator.git_review = commit.unwrap().map(std::sync::Arc::new);
    operator.reviewed_commit("Change").unwrap();

    assert!(operator.git_log(1).unwrap().contains("Change"));
}

/// An operator in `folder` whose sandbox records each Git call.
fn recorded(folder: &Path) -> (ToolOperator, Arc<Recorder>) {
    let recorder = Arc::new(Recorder::default());
    let mut operator = ToolOperator::new(folder.into());
    operator.git_sandbox = recorder.clone();
    (operator, recorder)
}

fn approve(operator: &mut ToolOperator, name: &str, input: Value) {
    let review = operator.review_git(name, &input);
    operator.git_review = review.unwrap().map(Arc::new);
}

#[test]
fn every_git_call_of_a_delegated_session_goes_through_the_sandbox() {
    let delegation = delegation();
    let (mut operator, recorder) = recorded(&delegation.own.path);
    operator.git_status(true, None).unwrap();
    operator.git_diff(false, None).unwrap();
    operator.git_log(3).unwrap();
    operator.git_show("HEAD").unwrap();
    approve(&mut operator, "git_add", json!({"path":"tracked.txt"}));
    operator.reviewed_add("tracked.txt").unwrap();
    approve(&mut operator, "git_commit", json!({"message":"Change"}));
    operator.reviewed_commit("Change").unwrap();

    let operations = recorder.operations();
    for operation in [
        "status",
        "diff",
        "log",
        "show",
        "rev-parse",
        "ls-files",
        "add",
        "write-tree",
        "commit",
    ] {
        assert!(
            operations.iter().any(|seen| seen == operation),
            "{operation}: {operations:?}"
        );
    }
    for (task, folder, _) in recorder.0.lock().unwrap().iter() {
        assert_eq!((task.as_str(), folder), ("own", &delegation.own.path));
    }
    let staged = git::run(&delegation.other.path, ["diff", "--cached", "--name-only"]);
    assert!(staged.unwrap().is_empty());
}

#[test]
fn a_lease_grants_no_decision_and_a_decision_replaces_no_lease() {
    let delegation = delegation();
    let (mut operator, recorder) = recorded(&delegation.own.path);
    let refused = operator
        .reviewed_add("tracked.txt")
        .unwrap_err()
        .to_string();
    assert!(refused.contains("no approval of its own"), "{refused}");
    assert!(recorder.operations().is_empty());

    approve(&mut operator, "git_add", json!({"path":"tracked.txt"}));
    delegation.record("lifecycle", json!("Releasing"));
    let reviewed = recorder.operations().len();
    let refused = operator
        .reviewed_add("tracked.txt")
        .unwrap_err()
        .to_string();
    assert!(refused.contains("lease"), "{refused}");
    assert_eq!(recorder.operations().len(), reviewed);
}

#[test]
fn a_path_into_another_worktree_starts_no_git() {
    let delegation = delegation();
    let (operator, recorder) = recorded(&delegation.own.path);
    let theirs = delegation.other.path.join("tracked.txt");
    std::os::unix::fs::symlink(&delegation.other.path, delegation.own.path.join("link")).unwrap();
    let before = delegation.started();

    for path in [
        "../other/tracked.txt",
        "link/tracked.txt",
        theirs.to_str().unwrap(),
    ] {
        let refused = operator.review_git("git_add", &json!({ "path": path }));
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("Security error"), "{refused}");
    }
    assert!(recorder.operations().is_empty());
    assert_eq!(delegation.started(), before);
}

#[test]
fn an_ordinary_session_never_uses_the_sandbox() {
    let repo = tempfile::tempdir().unwrap();
    init_repo(repo.path());
    let (operator, recorder) = recorded(repo.path());
    every_call(&operator);

    assert!(recorder.operations().is_empty());
}

#[cfg(target_os = "macos")]
#[path = "git_delegated_hook_tests.rs"]
mod hook;

#[path = "git_delegated_command_tests.rs"]
mod command;
