use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::runtime::session_task::now_millis;

mod git;
mod lifecycle;
mod persistence;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LeaseLifecycle {
    Creating,
    Active,
    Releasing,
    Released,
}

/// Git-verified ownership and disposition, not an execution sandbox.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WorktreeLease {
    pub task_id: String,
    pub parent_task_id: Option<String>,
    pub owner_id: String,
    pub lease_id: String,
    pub repository_root: PathBuf,
    pub common_dir: PathBuf,
    pub base_oid: String,
    pub branch: String,
    pub path: PathBuf,
    pub acquired_at: u64,
    pub lifecycle: LeaseLifecycle,
    pub result_oid: Option<String>,
    pub integration_oid: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorktreeLeaseManager {
    repository: PathBuf,
    state_dir: PathBuf,
}

impl WorktreeLeaseManager {
    /// Repository discovery must never depend on the location of state storage.
    pub fn new(repository: impl Into<PathBuf>, state_dir: impl Into<PathBuf>) -> Self {
        Self {
            repository: repository.into(),
            state_dir: state_dir.into(),
        }
    }

    pub fn lease_root(&self) -> PathBuf {
        self.state_dir.join("worktrees")
    }

    pub fn base_oid(&self) -> Result<String> {
        git::text(
            &self.repository,
            &["rev-parse", "--verify", "HEAD^{commit}"],
        )
    }

    pub fn lease_for_task(
        &self,
        task_id: &str,
        parent_task_id: Option<&str>,
        owner_id: &str,
        base_oid: &str,
    ) -> Result<WorktreeLease> {
        persistence::validate_id(task_id)?;
        persistence::validate_id(owner_id)?;
        if let Some(id) = parent_task_id {
            persistence::validate_id(id)?;
        }
        let (repository_root, common_dir) = git::identity(&self.repository)?;
        let _guard = self.lock()?;
        ensure!(
            !self.metadata_path(task_id).try_exists()?,
            "task already has a lease; reconcile it first"
        );
        ensure!(
            matches!(base_oid.len(), 40 | 64) && base_oid.bytes().all(|b| b.is_ascii_hexdigit()),
            "base must be a full commit OID"
        );
        let resolved = git::text(
            &repository_root,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{base_oid}^{{commit}}"),
            ],
        )?;
        ensure!(resolved == base_oid, "base commit identity mismatch");
        std::fs::create_dir_all(self.lease_root())?;
        let path = dunce::canonicalize(self.lease_root())?.join(task_id);
        ensure!(
            !path.try_exists()?,
            "lease path already exists; preserving it"
        );
        let lease_id = uuid::Uuid::new_v4().to_string();
        let mut lease = WorktreeLease {
            task_id: task_id.into(),
            parent_task_id: parent_task_id.map(ToOwned::to_owned),
            owner_id: owner_id.into(),
            lease_id: lease_id.clone(),
            repository_root,
            common_dir,
            base_oid: base_oid.into(),
            branch: format!("work/vexcoder-task/{lease_id}"),
            path,
            acquired_at: now_millis(),
            lifecycle: LeaseLifecycle::Creating,
            result_oid: None,
            integration_oid: None,
        };
        self.save(&lease)?;
        let reason = lease.lock_reason();
        let result = git::run(
            &lease.repository_root,
            [
                "worktree".as_ref(),
                "add".as_ref(),
                "--lock".as_ref(),
                "--reason".as_ref(),
                reason.as_ref(),
                "-b".as_ref(),
                lease.branch.as_ref(),
                "--".as_ref(),
                lease.path.as_os_str(),
                lease.base_oid.as_ref(),
            ],
        );
        if let Err(error) = result {
            // Retain intent if Git may have created anything. Never delete a worktree here.
            if !lease.path.try_exists()? && !git::registered(&lease.repository_root, &lease.path)? {
                std::fs::remove_file(self.metadata_path(task_id))?;
            }
            return Err(error).context("native Git worktree creation failed");
        }
        self.verify(&lease)?;
        ensure!(
            git::head(&lease.path)? == lease.base_oid,
            "worktree HEAD changed during creation; preserving it"
        );
        lease.lifecycle = LeaseLifecycle::Active;
        self.save(&lease)?;
        Ok(lease)
    }

    /// Reconcile a persisted intent with native Git, without deleting unknown data.
    pub fn reconcile(&self, task_id: &str) -> Result<WorktreeLease> {
        let _guard = self.lock()?;
        let mut lease = self.read(task_id)?;
        self.validate_identity(&lease)?;
        match lease.lifecycle {
            LeaseLifecycle::Creating => {
                self.verify(&lease)?;
                ensure!(
                    git::head(&lease.path)? == lease.base_oid,
                    "interrupted lease has changed HEAD; preserving it"
                );
                lease.lifecycle = LeaseLifecycle::Active;
                self.save(&lease)?;
            }
            LeaseLifecycle::Active => self.verify(&lease)?,
            LeaseLifecycle::Releasing => self.finish_release(&mut lease)?,
            LeaseLifecycle::Released => self.verify_released(&lease)?,
        }
        Ok(lease)
    }

    /// The saved lease, not yet checked against the repository. It starts no Git process.
    pub(crate) fn record(&self, task_id: &str) -> Result<WorktreeLease> {
        self.read(task_id)
    }

    pub fn load(&self, task_id: &str) -> Result<WorktreeLease> {
        let lease = self.read(task_id)?;
        self.validate_identity(&lease)?;
        if lease.lifecycle == LeaseLifecycle::Released {
            self.verify_released(&lease)?;
        } else {
            self.verify(&lease)?;
        }
        Ok(lease)
    }

    pub fn list(&self) -> Result<Vec<WorktreeLease>> {
        let mut leases = Vec::new();
        if !self.metadata_root().try_exists()? {
            return Ok(leases);
        }
        for entry in std::fs::read_dir(self.metadata_root())? {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .context("invalid lease filename")?;
            let lease = self.load(id)?;
            if lease.lifecycle != LeaseLifecycle::Released {
                leases.push(lease);
            }
        }
        leases.sort_by(|left, right| left.task_id.cmp(&right.task_id));
        Ok(leases)
    }

    fn validate_identity(&self, lease: &WorktreeLease) -> Result<()> {
        let (root, common) = git::identity(&self.repository)?;
        ensure!(
            root == lease.repository_root && common == lease.common_dir,
            "lease repository identity mismatch"
        );
        uuid::Uuid::parse_str(&lease.lease_id).context("invalid lease identity")?;
        persistence::validate_id(&lease.task_id)?;
        persistence::validate_id(&lease.owner_id)?;
        ensure!(
            lease.branch == format!("work/vexcoder-task/{}", lease.lease_id),
            "lease branch ownership mismatch"
        );
        let parent = lease.path.parent().context("lease path has no parent")?;
        ensure!(
            dunce::canonicalize(parent)? == dunce::canonicalize(self.lease_root())?,
            "lease path escapes its root"
        );
        ensure!(lease.path.is_absolute(), "lease path must be absolute");
        Ok(())
    }
}

impl WorktreeLease {
    fn lock_reason(&self) -> String {
        format!("vexcoder lease {}", self.lease_id)
    }
}
