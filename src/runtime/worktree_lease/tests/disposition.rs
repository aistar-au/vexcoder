use super::*;

#[test]
fn clean_release_retains_durable_disposition_and_task_branch() {
    let f = Fixture::new();
    let lease = f.lease("task-clean");
    f.manager.release(&lease.task_id).unwrap();
    assert!(!lease.path.exists());
    assert!(f.manager.list().unwrap().is_empty());
    let released = f.manager.load(&lease.task_id).unwrap();
    assert_eq!(released.lifecycle, LeaseLifecycle::Released);
    assert_eq!(
        released.result_oid.as_deref(),
        Some(lease.base_oid.as_str())
    );
    assert!(released.integration_oid.is_some());
    f.manager.release(&lease.task_id).unwrap();
    assert_eq!(
        git::text(f.repo.path(), &["rev-parse", &lease.branch]).unwrap(),
        lease.base_oid
    );
}

#[test]
fn tracked_untracked_and_ignored_work_are_preserved() {
    for path in ["tracked.txt", "untracked.txt", "ignored.txt"] {
        let f = Fixture::new();
        let lease = f.lease("task-dirty");
        std::fs::write(lease.path.join(path), "keep this data").unwrap();
        assert!(f.manager.release(&lease.task_id).is_err(), "{path}");
        assert_eq!(
            std::fs::read_to_string(lease.path.join(path)).unwrap(),
            "keep this data"
        );
        assert_eq!(
            f.manager.load(&lease.task_id).unwrap().lifecycle,
            LeaseLifecycle::Active
        );
    }
}

#[test]
fn committed_work_requires_verified_integration_before_release() {
    let f = Fixture::new();
    let lease = f.lease("task-commit");
    std::fs::write(lease.path.join("tracked.txt"), "task commit\n").unwrap();
    git::run(&lease.path, ["commit", "-am", "task result"]).unwrap();
    let result = git::head(&lease.path).unwrap();
    assert_ne!(result, lease.base_oid);
    assert!(f.manager.release(&lease.task_id).is_err());
    assert!(lease.path.exists());
    git::run(f.repo.path(), ["merge", "--ff-only", &lease.branch]).unwrap();
    f.manager.release(&lease.task_id).unwrap();
    let released = f.manager.load(&lease.task_id).unwrap();
    assert_eq!(released.result_oid.as_deref(), Some(result.as_str()));
    assert_eq!(released.integration_oid.as_deref(), Some(result.as_str()));
}

#[test]
fn unrelated_lock_and_branch_changes_are_never_removed() {
    let f = Fixture::new();
    let lease = f.lease("task-owned");
    git::run(
        f.repo.path(),
        [
            "worktree".as_ref(),
            "unlock".as_ref(),
            lease.path.as_os_str(),
        ],
    )
    .unwrap();
    git::run(
        f.repo.path(),
        [
            "worktree".as_ref(),
            "lock".as_ref(),
            "--reason".as_ref(),
            "other owner".as_ref(),
            lease.path.as_os_str(),
        ],
    )
    .unwrap();
    assert!(f.manager.release(&lease.task_id).is_err());
    assert!(lease.path.exists());
    git::run(&lease.path, ["switch", "-c", "other-branch"]).unwrap();
    assert!(f.manager.release(&lease.task_id).is_err());
    assert!(lease.path.exists());
}

#[test]
fn moving_parent_head_does_not_change_immutable_lease_base() {
    let f = Fixture::new();
    let lease = f.lease("task-base");
    std::fs::write(f.repo.path().join("tracked.txt"), "parent advanced\n").unwrap();
    git::run(f.repo.path(), ["commit", "-am", "parent advanced"]).unwrap();
    assert_ne!(f.manager.base_oid().unwrap(), lease.base_oid);
    assert_eq!(
        f.manager.load(&lease.task_id).unwrap().base_oid,
        lease.base_oid
    );
    f.manager.release(&lease.task_id).unwrap();
}

#[test]
fn integration_conflict_preserves_task_commit_and_active_lease() {
    let f = Fixture::new();
    let lease = f.lease("task-conflict");
    for (root, content) in [(f.repo.path(), "parent"), (lease.path.as_path(), "worker")] {
        std::fs::write(root.join("tracked.txt"), content).unwrap();
        git::run(root, ["commit", "-am", content]).unwrap();
    }
    let result = git::head(&lease.path).unwrap();
    assert!(git::run(f.repo.path(), ["merge", "--no-edit", &lease.branch]).is_err());
    assert_eq!(
        git::text(f.repo.path(), &["rev-parse", "--verify", "MERGE_HEAD"]).unwrap(),
        result
    );
    assert!(f.manager.release(&lease.task_id).is_err());
    assert_eq!(f.manager.load(&lease.task_id).unwrap(), lease);
    assert_eq!(git::head(&lease.path).unwrap(), result);
    assert_eq!(
        std::fs::read_to_string(lease.path.join("tracked.txt")).unwrap(),
        "worker"
    );
}
