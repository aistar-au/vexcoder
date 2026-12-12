use crate::app::task_facade::{
    DelegateError, facade_delegate_session_task, facade_get_session_task,
    facade_list_session_tasks, facade_release_session_task, facade_update_session_task_status,
};
use crate::runtime::{SessionTaskStatus, WorktreeLeaseManager};

struct Fixture {
    repo: tempfile::TempDir,
    manager: WorktreeLeaseManager,
}
impl Fixture {
    fn new() -> Self {
        let repo = tempfile::tempdir().unwrap();
        crate::test_support::git::init_repo(repo.path());
        let manager = WorktreeLeaseManager::new(
            repo.path(),
            crate::runtime::TaskState::state_dir_from(repo.path()),
        );
        Self { repo, manager }
    }
    fn metadata_path(&self, id: &str) -> std::path::PathBuf {
        crate::runtime::TaskState::state_dir_from(self.repo.path())
            .join("worktree-leases")
            .join(format!("{id}.json"))
    }
}

fn configure_worker(f: &Fixture) {
    std::fs::create_dir_all(f.repo.path().join(".vex")).unwrap();
    std::fs::write(
        f.repo.path().join(".vex/agents.toml"),
        "[[agents]]\nname = \"worker\"\nisolation = \"worktree\"\nmax_parallel_tasks = 2\n",
    )
    .unwrap();
}

fn delegate(f: &Fixture) -> String {
    configure_worker(f);
    facade_delegate_session_task(
        f.repo.path(),
        Some("parent".into()),
        "worker",
        "inspect workspace",
    )
    .unwrap()
    .session_task_id
}

#[rstest::rstest]
#[case(false)]
#[case(true)]
fn facade_release_and_status_cannot_complete_a_dirty_worktree(#[case] autocrlf: bool) {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    crate::test_support::git::run(
        f.repo.path(),
        &[
            "config",
            "core.autocrlf",
            if autocrlf { "true" } else { "false" },
        ],
    );
    let id = delegate(&f);
    let lease = f.manager.load(&id).unwrap();
    let original = std::fs::read(lease.path.join("tracked.txt")).unwrap();
    std::fs::write(lease.path.join("tracked.txt"), "preserve task history").unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).is_err());
    assert!(facade_update_session_task_status(f.repo.path(), &id, "completed").is_err());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "pending"
    );
    assert_eq!(
        std::fs::read_to_string(lease.path.join("tracked.txt")).unwrap(),
        "preserve task history"
    );
    std::fs::write(lease.path.join("tracked.txt"), original).unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).unwrap());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        SessionTaskStatus::Completed.to_string()
    );
}

#[test]
fn facade_missing_or_corrupt_lease_does_not_complete_task() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let id = delegate(&f);
    let lease = f.manager.load(&id).unwrap();
    std::fs::write(f.metadata_path(&id), b"{").unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).is_err());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "pending"
    );
    assert!(lease.path.exists());
}

#[test]
fn failed_worktree_add_never_publishes_a_session_task() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    configure_worker(&f);
    let root = f.repo.path();
    // A real branch blocks creation of every child ref under the lease prefix.
    crate::test_support::git::run(root, &["branch", "work/vexcoder-task"]);
    let dirty = root.join("tracked.txt");
    let edit = b"preserve unintegrated edit\n";
    std::fs::write(&dirty, edit).unwrap();
    let status = || {
        crate::git::run(
            root,
            ["status", "--porcelain=v1", "-z", "--untracked-files=no"],
        )
        .unwrap()
    };
    let original_status = status();
    assert_eq!(original_status, b" M tracked.txt\0");
    let refs = crate::git::run(root, ["show-ref", "--head"]).unwrap();
    let metadata = root.join(".git/worktrees");
    assert!(!metadata.try_exists().unwrap());
    let before = crate::git::run(root, ["worktree", "list", "--porcelain", "-z"]).unwrap();
    let result =
        facade_delegate_session_task(root, Some("parent".into()), "worker", "inspect workspace");
    let Err(DelegateError::Internal(error)) = result else {
        panic!("expected native worktree add failure");
    };
    assert_eq!(error.to_string(), "native Git worktree creation failed");
    let exit = error
        .downcast_ref::<crate::git::GitExit>()
        .expect("native Git exit status");
    assert!(matches!(exit.0.code(), Some(code) if code != 0));
    assert_eq!(std::fs::read(dirty).unwrap(), edit);
    assert_eq!(status(), original_status);
    assert_eq!(crate::git::run(root, ["show-ref", "--head"]).unwrap(), refs);
    assert!(!metadata.try_exists().unwrap());
    let records = crate::runtime::TaskState::state_dir_from(root).join("worktree-leases");
    assert!(
        std::fs::read_dir(records)
            .unwrap()
            .all(|e| e.unwrap().file_name() == ".leases.lock")
    );
    assert!(facade_list_session_tasks(root).unwrap().is_empty());
    assert!(f.manager.list().unwrap().is_empty());
    assert!(
        std::fs::read_dir(f.manager.lease_root())
            .unwrap()
            .next()
            .is_none()
    );
    assert_eq!(
        crate::git::run(root, ["worktree", "list", "--porcelain", "-z"]).unwrap(),
        before
    );
    assert_eq!(
        crate::git::text(root, &["rev-parse", "work/vexcoder-task"]).unwrap(),
        f.manager.base_oid().unwrap()
    );
}

#[rstest::rstest]
#[case("owner_id")]
#[case("parent_task_id")]
#[case("task_id")]
fn changed_lease_ownership_preserves_pending_task(#[case] field: &str) {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let id = delegate(&f);
    let lease = f.manager.load(&id).unwrap();
    let mut metadata = serde_json::to_value(&lease).unwrap();
    metadata[field] = serde_json::json!("unrelated");
    std::fs::write(f.metadata_path(&id), serde_json::to_vec(&metadata).unwrap()).unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).is_err());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "pending"
    );
    assert!(lease.path.join("tracked.txt").is_file());
}
