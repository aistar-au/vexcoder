use std::path::Path;

use super::{LeaseLifecycle, WorktreeLease, WorktreeLeaseManager, git};

mod creation;
mod disposition;
mod recovery;
mod workspace;

use crate::test_support::git::init_repo;

struct Fixture {
    repo: tempfile::TempDir,
    state: tempfile::TempDir,
    manager: WorktreeLeaseManager,
}

impl Fixture {
    fn new() -> Self {
        let repo = tempfile::tempdir().unwrap();
        let state = tempfile::Builder::new()
            .prefix("lease state ")
            .tempdir()
            .unwrap();
        init_repo(repo.path());
        let manager = WorktreeLeaseManager::new(repo.path(), state.path());
        Self {
            repo,
            state,
            manager,
        }
    }

    fn lease(&self, task: &str) -> WorktreeLease {
        self.manager
            .lease_for_task(
                task,
                Some("parent"),
                "worker",
                &self.manager.base_oid().unwrap(),
            )
            .unwrap()
    }

    fn write_metadata(&self, lease: &WorktreeLease) {
        crate::util::write_json_safe(
            &self.manager.metadata_path(&lease.task_id),
            lease,
            "fixture",
        )
        .unwrap();
    }
}
