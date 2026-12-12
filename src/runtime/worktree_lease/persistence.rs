use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use std::fs::{File, OpenOptions};
use std::path::PathBuf;

use super::{WorktreeLease, WorktreeLeaseManager};

pub(super) fn validate_id(id: &str) -> Result<()> {
    ensure!(
        crate::agents::is_filesystem_safe(id) && !id.starts_with('-') && id.len() <= 240,
        "invalid lease task or owner ID"
    );
    Ok(())
}

impl WorktreeLeaseManager {
    pub(super) fn metadata_root(&self) -> PathBuf {
        self.state_dir.join("worktree-leases")
    }

    pub(super) fn metadata_path(&self, task_id: &str) -> PathBuf {
        self.metadata_root().join(format!("{task_id}.json"))
    }

    pub(super) fn lock(&self) -> Result<File> {
        std::fs::create_dir_all(self.metadata_root())?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.metadata_root().join(".leases.lock"))?;
        file.lock_exclusive()?;
        Ok(file)
    }

    pub(super) fn read(&self, task_id: &str) -> Result<WorktreeLease> {
        validate_id(task_id)?;
        let path = self.metadata_path(task_id);
        ensure!(
            !std::fs::symlink_metadata(&path)?.file_type().is_symlink(),
            "lease metadata must not be a symlink"
        );
        let lease: WorktreeLease = serde_json::from_slice(&std::fs::read(path)?).context(
            "unverified or legacy lease metadata; preserve worktree for operator recovery",
        )?;
        ensure!(lease.task_id == task_id, "lease task ownership mismatch");
        Ok(lease)
    }

    pub(super) fn save(&self, lease: &WorktreeLease) -> Result<()> {
        crate::util::write_json_safe(&self.metadata_path(&lease.task_id), lease, "worktree lease")
    }
}
