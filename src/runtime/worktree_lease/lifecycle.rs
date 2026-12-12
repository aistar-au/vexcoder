use anyhow::{Context, Result, ensure};
use std::path::Path;

use super::{LeaseLifecycle, WorktreeLease, WorktreeLeaseManager, git};

impl WorktreeLeaseManager {
    pub(super) fn verify(&self, lease: &WorktreeLease) -> Result<()> {
        self.validate_identity(lease)?;
        ensure!(
            !std::fs::symlink_metadata(&lease.path)?
                .file_type()
                .is_symlink(),
            "lease worktree must not be a symlink"
        );
        let (root, common) = git::identity(&lease.path)?;
        ensure!(
            root == dunce::canonicalize(&lease.path)? && common == lease.common_dir,
            "worktree Git identity mismatch"
        );
        let registration = git::worktrees(&lease.repository_root)?
            .into_iter()
            .find(|w| w.path == lease.path)
            .context("lease is not registered with Git; preserving it")?;
        ensure!(
            registration.branch == format!("refs/heads/{}", lease.branch),
            "worktree branch ownership mismatch"
        );
        let reason = lease.lock_reason();
        if lease.lifecycle != LeaseLifecycle::Releasing {
            ensure!(
                registration.locked.as_deref() == Some(reason.as_str()),
                "worktree lock ownership mismatch"
            );
        } else {
            ensure!(
                registration.locked.is_none()
                    || registration.locked.as_deref() == Some(reason.as_str()),
                "worktree lock ownership changed"
            );
        }
        Ok(())
    }

    /// Ordinary release never forces removal, deletes a branch, or deletes a directory recursively.
    pub fn release(&self, task_id: &str) -> Result<()> {
        let _guard = self.lock()?;
        let mut lease = self.read(task_id)?;
        self.validate_identity(&lease)?;
        if lease.lifecycle == LeaseLifecycle::Released {
            return self.verify_released(&lease);
        }
        if lease.lifecycle != LeaseLifecycle::Releasing {
            self.verify(&lease)?;
            ensure!(
                lease.lifecycle == LeaseLifecycle::Active,
                "reconcile interrupted creation before release"
            );
            self.require_clean(&lease)?;
            let result = git::head(&lease.path)?;
            let integrated = git::head(&lease.repository_root)?;
            self.require_integrated(&lease, &result, &integrated)?;
            lease.result_oid = Some(result);
            lease.integration_oid = Some(integrated);
            lease.lifecycle = LeaseLifecycle::Releasing;
            self.save(&lease)?;
        }
        self.finish_release(&mut lease)
    }

    fn require_clean(&self, lease: &WorktreeLease) -> Result<()> {
        let status = git::run(
            &lease.path,
            [
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignored=matching",
            ],
        )?;
        ensure!(
            status.is_empty(),
            "worktree contains tracked, untracked or ignored changes; preserving it"
        );
        Ok(())
    }

    fn require_integrated(
        &self,
        lease: &WorktreeLease,
        result: &str,
        integration: &str,
    ) -> Result<()> {
        git::run(
            &lease.repository_root,
            ["merge-base", "--is-ancestor", &lease.base_oid, result],
        )
        .context("task branch no longer descends from its immutable base; preserving it")?;
        if result != lease.base_oid {
            git::run(
                &lease.repository_root,
                ["merge-base", "--is-ancestor", result, integration],
            )
            .context(
                "task commits are not integrated into the owning repository; preserving them",
            )?;
        }
        Ok(())
    }

    pub(super) fn finish_release(&self, lease: &mut WorktreeLease) -> Result<()> {
        if git::registered(&lease.repository_root, &lease.path)? {
            self.verify(lease)?;
            self.require_clean(lease)?;
            ensure!(
                Some(git::head(&lease.path)?.as_str()) == lease.result_oid.as_deref(),
                "worktree changed during release; preserving it"
            );
            // Recheck reachability against the current integration branch immediately before removal.
            self.require_integrated(
                lease,
                lease.result_oid.as_deref().context("missing result OID")?,
                &git::head(&lease.repository_root)?,
            )?;
            let registration = git::worktrees(&lease.repository_root)?
                .into_iter()
                .find(|w| w.path == lease.path)
                .context("missing registration")?;
            if registration.locked.is_some() {
                git::run(
                    &lease.repository_root,
                    [
                        "worktree".as_ref(),
                        "unlock".as_ref(),
                        "--".as_ref(),
                        lease.path.as_os_str(),
                    ],
                )?;
            }
            let result = git::run(
                &lease.repository_root,
                [
                    "worktree".as_ref(),
                    "remove".as_ref(),
                    "--".as_ref(),
                    lease.path.as_os_str(),
                ],
            );
            if let Err(error) = result {
                let reason = lease.lock_reason();
                let relock = git::run(
                    &lease.repository_root,
                    [
                        "worktree".as_ref(),
                        "lock".as_ref(),
                        "--reason".as_ref(),
                        reason.as_ref(),
                        "--".as_ref(),
                        lease.path.as_os_str(),
                    ],
                );
                return match relock {
                    Ok(_) => Err(error)
                        .context("Git refused ordinary removal; worktree retained and relocked"),
                    Err(lock_error) => Err(error).context(format!(
                        "Git refused removal; relock also failed: {lock_error}"
                    )),
                };
            }
        }
        self.verify_released(lease)?;
        lease.lifecycle = LeaseLifecycle::Released;
        self.save(lease)
    }

    pub(super) fn verify_released(&self, lease: &WorktreeLease) -> Result<()> {
        ensure!(
            !lease.path.try_exists()? && !git::registered(&lease.repository_root, &lease.path)?,
            "release is incomplete; preserving lease metadata"
        );
        let result = lease
            .result_oid
            .as_deref()
            .context("missing durable disposition OID")?;
        let retained = git::text(
            &lease.repository_root,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/heads/{}", lease.branch),
            ],
        )?;
        ensure!(
            retained == result,
            "retained task branch changed after release"
        );
        let integration = lease
            .integration_oid
            .as_deref()
            .context("missing integration OID")?;
        self.require_integrated(lease, result, integration)
    }

    /// Repair only an already owned worktree, possibly moved within this lease root.
    pub fn repair(&self, task_id: &str, path: &Path) -> Result<WorktreeLease> {
        let _guard = self.lock()?;
        let mut lease = self.read(task_id)?;
        self.validate_identity(&lease)?;
        ensure!(
            lease.lifecycle == LeaseLifecycle::Active,
            "repair requires an active lease"
        );
        let path = dunce::canonicalize(path)?;
        ensure!(
            path.parent() == Some(dunce::canonicalize(self.lease_root())?.as_path()),
            "repair path escapes lease root"
        );
        ensure!(
            git::identity(&path)?.1 == lease.common_dir,
            "repair repository mismatch"
        );
        let registration = git::worktrees(&lease.repository_root)?
            .into_iter()
            .find(|w| w.path == lease.path)
            .context("missing owned registration")?;
        ensure!(
            registration.branch == format!("refs/heads/{}", lease.branch)
                && registration.locked.as_deref() == Some(lease.lock_reason().as_str()),
            "repair ownership mismatch"
        );
        ensure!(
            git::text(&path, &["symbolic-ref", "HEAD"])? == registration.branch,
            "repair branch mismatch"
        );
        git::run(
            &lease.repository_root,
            [
                "worktree".as_ref(),
                "repair".as_ref(),
                "--".as_ref(),
                path.as_os_str(),
            ],
        )?;
        lease.path = path;
        self.verify(&lease)?;
        self.save(&lease)?;
        Ok(lease)
    }
}
