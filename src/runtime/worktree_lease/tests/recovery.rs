use super::*;

#[test]
fn restart_reconciles_interrupted_creation() {
    let f = Fixture::new();
    let mut lease = f.lease("task-interrupted");
    lease.lifecycle = LeaseLifecycle::Creating;
    f.write_metadata(&lease);
    let manager = WorktreeLeaseManager::new(f.repo.path(), f.state.path());
    assert_eq!(
        manager.reconcile(&lease.task_id).unwrap().lifecycle,
        LeaseLifecycle::Active
    );
    manager.release(&lease.task_id).unwrap();
}

#[test]
fn restart_finishes_release_after_git_removed_worktree() {
    let f = Fixture::new();
    let mut lease = f.lease("task-release");
    lease.lifecycle = LeaseLifecycle::Releasing;
    lease.result_oid = Some(lease.base_oid.clone());
    lease.integration_oid = Some(lease.base_oid.clone());
    f.write_metadata(&lease);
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
            "remove".as_ref(),
            lease.path.as_os_str(),
        ],
    )
    .unwrap();
    let restarted = WorktreeLeaseManager::new(f.repo.path(), f.state.path());
    assert_eq!(
        restarted.reconcile(&lease.task_id).unwrap().lifecycle,
        LeaseLifecycle::Released
    );
}

#[test]
fn moved_worktree_is_preserved_and_repaired_only_with_owned_identity() {
    let f = Fixture::new();
    let lease = f.lease("task-moved");
    let moved = lease.path.with_file_name("moved path");
    std::fs::rename(&lease.path, &moved).unwrap();
    assert!(f.manager.load(&lease.task_id).is_err());
    assert!(f.manager.release(&lease.task_id).is_err());
    assert_eq!(
        std::fs::read_to_string(moved.join("tracked.txt")).unwrap(),
        "base\n"
    );
    let repaired = f.manager.repair(&lease.task_id, &moved).unwrap();
    assert_eq!(repaired.path, dunce::canonicalize(&moved).unwrap());
    f.manager.release(&lease.task_id).unwrap();
}

#[test]
fn missing_or_legacy_metadata_never_authorizes_worktree_deletion() {
    let f = Fixture::new();
    let lease = f.lease("task-legacy");
    std::fs::write(f.manager.metadata_path(&lease.task_id), serde_json::to_vec(&serde_json::json!({
        "task_id": lease.task_id, "parent_task_id": "parent", "path": lease.path, "acquired_at": 1
    })).unwrap()).unwrap();
    assert!(f.manager.load(&lease.task_id).is_err());
    assert!(f.manager.release(&lease.task_id).is_err());
    assert!(lease.path.exists());
    std::fs::remove_file(f.manager.metadata_path(&lease.task_id)).unwrap();
    assert!(f.manager.release(&lease.task_id).is_err());
    assert!(lease.path.exists());
}

#[test]
fn foreign_repository_or_tampered_path_is_preserved() {
    let f = Fixture::new();
    let other = Fixture::new();
    let mut lease = f.lease("task-tamper");
    let original = lease.path.clone();
    lease.path = other.repo.path().to_path_buf();
    f.write_metadata(&lease);
    assert!(f.manager.release(&lease.task_id).is_err());
    assert!(original.exists());
    assert!(other.repo.path().join("tracked.txt").exists());
    lease.path = original;
    lease.common_dir = other.repo.path().join(".git");
    f.write_metadata(&lease);
    assert!(f.manager.release(&lease.task_id).is_err());
}

#[cfg(unix)]
#[test]
fn nul_porcelain_preserves_newline_repository_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("repo\nname");
    std::fs::create_dir(&root).unwrap();
    init_repo(&root);
    let records = git::worktrees(&root).unwrap();
    assert_eq!(records[0].path, dunce::canonicalize(root).unwrap());
}

#[cfg(unix)]
#[test]
fn nul_porcelain_preserves_non_utf8_path_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let records =
        git::parse_worktrees(b"worktree /repo-\xff\0HEAD abc\0branch refs/heads/main\0\0").unwrap();
    assert_eq!(records[0].path.as_os_str().as_bytes(), b"/repo-\xff");
}

#[test]
fn missing_worktree_keeps_registration_and_metadata_until_restored() {
    let f = Fixture::new();
    let lease = f.lease("task-offline");
    let path = f.manager.metadata_path(&lease.task_id);
    let original = std::fs::read(&path).unwrap();
    let offline = f.state.path().join("offline");
    std::fs::rename(&lease.path, &offline).unwrap();
    let restarted = WorktreeLeaseManager::new(f.repo.path(), f.state.path());
    assert!(restarted.reconcile(&lease.task_id).is_err());
    assert!(restarted.release(&lease.task_id).is_err());
    assert!(restarted.repair(&lease.task_id, &offline).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(git::registered(f.repo.path(), &lease.path).unwrap());
    std::fs::rename(&offline, &lease.path).unwrap();
    assert_eq!(restarted.reconcile(&lease.task_id).unwrap(), lease);
    restarted.release(&lease.task_id).unwrap();
}
