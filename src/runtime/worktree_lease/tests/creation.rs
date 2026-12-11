use super::*;

#[test]
fn failed_git_creation_does_not_publish_a_lease() {
    let temp = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let manager = WorktreeLeaseManager::new(temp.path(), state.path());
    assert!(
        manager
            .lease_for_task("task-failed", Some("parent"), "worker", &"0".repeat(40))
            .is_err()
    );
    assert!(!manager.metadata_path("task-failed").exists());
    assert!(!manager.lease_root().join("task-failed").exists());
}

#[test]
fn external_state_and_nested_repository_record_real_branch_identity() {
    let f = Fixture::new();
    let nested = f.repo.path().join("nested path");
    std::fs::create_dir(&nested).unwrap();
    let manager = WorktreeLeaseManager::new(&nested, f.state.path());
    let base = manager.base_oid().unwrap();
    let lease = manager
        .lease_for_task("task-one", Some("parent"), "worker", &base)
        .unwrap();
    assert_eq!(lease.lifecycle, LeaseLifecycle::Active);
    assert_eq!(lease.base_oid, base);
    assert_eq!(
        lease.repository_root,
        std::fs::canonicalize(f.repo.path()).unwrap()
    );
    assert_eq!(
        lease.common_dir,
        std::fs::canonicalize(f.repo.path().join(".git")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(lease.path.join("tracked.txt")).unwrap(),
        "base\n"
    );
    assert_eq!(
        git::text(&lease.path, &["symbolic-ref", "HEAD"]).unwrap(),
        format!("refs/heads/{}", lease.branch)
    );
    assert_eq!(manager.load("task-one").unwrap(), lease);
    assert_eq!(manager.list().unwrap().len(), 1);
    manager.release("task-one").unwrap();
}

#[test]
fn existing_branches_and_paths_are_not_overwritten() {
    let f = Fixture::new();
    git::run(f.repo.path(), ["branch", "work/vexcoder-task/task-used"]).unwrap();
    let lease = f.lease("task-used");
    assert_ne!(lease.branch, "work/vexcoder-task/task-used");
    f.manager.release(&lease.task_id).unwrap();
    assert!(
        git::text(
            f.repo.path(),
            &["rev-parse", "work/vexcoder-task/task-used"]
        )
        .is_ok()
    );
    std::fs::create_dir_all(f.manager.lease_root().join("task-path")).unwrap();
    std::fs::write(f.manager.lease_root().join("task-path/keep"), "preserve").unwrap();
    assert!(
        f.manager
            .lease_for_task("task-path", None, "worker", &f.manager.base_oid().unwrap())
            .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(f.manager.lease_root().join("task-path/keep")).unwrap(),
        "preserve"
    );
}

#[test]
fn invalid_ids_and_non_oid_bases_are_rejected() {
    let f = Fixture::new();
    let base = f.manager.base_oid().unwrap();
    for id in ["../other", "", "x/y", "C:\\other", ".", "--force"] {
        assert!(
            f.manager.lease_for_task(id, None, "worker", &base).is_err(),
            "{id}"
        );
    }
    for base in ["HEAD", "--help", "deadbeef"] {
        assert!(
            f.manager
                .lease_for_task("task-base", None, "worker", base)
                .is_err()
        );
    }
}

#[test]
fn concurrent_duplicate_creation_has_exactly_one_owner() {
    let f = Fixture::new();
    let base = f.manager.base_oid().unwrap();
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let run = || {
            barrier.wait();
            f.manager
                .lease_for_task("task-same", Some("parent"), "worker", &base)
        };
        let first = scope.spawn(run);
        let second = scope.spawn(run);
        assert_ne!(
            first.join().unwrap().is_ok(),
            second.join().unwrap().is_ok()
        );
    });
    assert_eq!(f.manager.list().unwrap().len(), 1);
    f.manager.release("task-same").unwrap();
}

#[test]
fn two_mutable_tasks_have_disjoint_paths_and_branches() {
    let f = Fixture::new();
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| f.lease("task-a"));
        let b = scope.spawn(|| f.lease("task-b"));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_ne!(a.branch, b.branch);
    assert_ne!(a.path, b.path);
    assert!(git::run(&b.path, ["switch", &a.branch]).is_err());
    std::fs::write(a.path.join("tracked.txt"), "alpha").unwrap();
    assert_eq!(
        std::fs::read_to_string(b.path.join("tracked.txt")).unwrap(),
        "base\n"
    );
    let operator = crate::tools::ToolOperator::new(a.path.clone());
    assert!(operator.read_file("../task-b/tracked.txt").is_err());
    assert!(operator.git_add("../task-b/tracked.txt").is_err());
    f.manager.release("task-b").unwrap();
    assert!(f.manager.release("task-a").is_err());
}

#[test]
fn metadata_write_failure_prevents_git_creation() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.manager.metadata_root().join("task-write.json.tmp")).unwrap();
    assert!(
        f.manager
            .lease_for_task("task-write", None, "worker", &f.manager.base_oid().unwrap())
            .is_err()
    );
    assert!(!f.manager.lease_root().join("task-write").exists());
    assert!(!f.manager.metadata_path("task-write").exists());
    assert_eq!(git::worktrees(f.repo.path()).unwrap().len(), 1);
}
