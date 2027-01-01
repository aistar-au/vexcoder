use crate::app::task_facade::{
    facade_delegate_session_task, facade_get_session_task, facade_release_session_task,
    facade_update_session_task_status,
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

fn session(
    f: &Fixture,
) -> (
    crate::app::TuiMode,
    crate::runtime::WorktreeLease,
    crate::runtime::WorktreeLease,
) {
    let own = f.manager.load(&delegate(f)).unwrap();
    let other = f.manager.load(&delegate(f)).unwrap();
    let mut config = crate::config::Config::default_for_tui();
    config.working_dir = own.path.clone();
    (
        crate::app::TuiMode::new_with_config(None, config),
        own,
        other,
    )
}

#[test]
fn validation_keeps_the_lease_that_started_the_session() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let (mut mode, mut own, _) = session(&f);
    let before = crate::git::started(&own.path);
    own.acquired_at += 1;
    std::fs::write(
        f.metadata_path(&own.task_id),
        serde_json::to_vec(&own).unwrap(),
    )
    .unwrap();
    mode.handle_run_command("git status");
    let history = mode.history_lines().join("\n");
    assert!(history.contains("lease"), "{history}");
    assert_eq!(crate::git::started(&own.path), before);
}

fn delegate(f: &Fixture) -> String {
    std::fs::create_dir_all(f.repo.path().join(".vex")).unwrap();
    std::fs::write(
        f.repo.path().join(".vex/agents.toml"),
        "[[agents]]\nname = \"worker\"\nisolation = \"worktree\"\nmax_parallel_tasks = 2\n",
    )
    .unwrap();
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
