//! Git in a session whose folder is a leased worktree. Every call goes through the sandbox, bound
//! to the lease as it was when the session began. An ordinary folder has no such binding.
use super::{GitApproval, GitRequest, GitSandbox, invoke};
use crate::runtime::worktree_lease::LeaseLifecycle;
use crate::runtime::{
    CommandRequest, SandboxKind, WorktreeLease, WorktreeLeaseManager, block_on_context_task,
};
use anyhow::{Context, Result, ensure};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NOT_COPIED: &str = "New Git objects of this worktree were not copied to the repository.";

#[derive(Debug)]
pub(crate) struct Delegated {
    state_dir: PathBuf,
    /// The leased worktree, as delegation lays it out: `<state_dir>/worktrees/<task_id>`.
    folder: PathBuf,
    task_id: String,
    /// The saved lease when the session began. A missing one refuses every call.
    began: Option<WorktreeLease>,
}

impl Delegated {
    /// Reads folders and the lease file only. It starts no Git process.
    pub(crate) fn find(working_dir: &Path) -> Option<Self> {
        let working_dir = dunce::canonicalize(working_dir).ok()?;
        working_dir.ancestors().find_map(|folder| {
            let worktrees = folder.parent()?;
            let state_dir = worktrees.parent()?;
            let task_id = folder.file_name()?.to_str()?;
            if worktrees.file_name()? != "worktrees" || !state_dir.join("worktree-leases").is_dir()
            {
                return None;
            }
            Some(Self {
                state_dir: state_dir.into(),
                folder: folder.into(),
                task_id: task_id.into(),
                began: WorktreeLeaseManager::new(folder, state_dir)
                    .record(task_id)
                    .ok(),
            })
        })
    }

    /// The lease, when it is still the active one that the session began with.
    pub(crate) fn lease(&self) -> Result<(WorktreeLeaseManager, WorktreeLease)> {
        let began = self
            .began
            .as_ref()
            .context("This worktree has no readable lease.")?;
        let manager = WorktreeLeaseManager::new(&began.repository_root, &self.state_dir);
        let now = manager
            .record(&self.task_id)
            .context("The worktree lease can no longer be read.")?;
        ensure!(
            now == *began && now.lifecycle == LeaseLifecycle::Active,
            "The worktree lease is not the active one that this session began with."
        );
        ensure!(
            now.path == self.folder,
            "The worktree lease is for another folder."
        );
        Ok((manager, now))
    }

    /// The command of a delegated task, confined to its worktree. There is no unconfined form.
    pub(crate) fn command(
        &self,
        sandbox: SandboxKind,
        request: CommandRequest,
    ) -> Result<CommandRequest> {
        // The lease comes first, so that a bad one is told as such on every system.
        let (_, lease) = self.lease()?;
        let folder = request
            .working_dir
            .as_deref()
            .context("Missing command folder.")?;
        let folder = dunce::canonicalize(folder)?;
        ensure!(
            folder.starts_with(&lease.path),
            "The command folder is outside the original worktree lease."
        );
        ensure!(
            sandbox == SandboxKind::MacosExec && cfg!(target_os = "macos"),
            "A delegated task runs commands only with the `macos-exec` sandbox. No command ran."
        );
        let profile = super::os_sandbox::command_profile(&lease, &self.state_dir)?;
        let mut args = vec!["-p".into(), profile, request.program];
        args.extend(request.args);
        Ok(CommandRequest {
            program: "/usr/bin/sandbox-exec".into(),
            args,
            working_dir: Some(folder),
        })
    }

    /// Runs one Git command in the sandbox. There is no fallback to the host.
    pub(crate) fn run(
        &self,
        cwd: &Path,
        argv: Vec<OsString>,
        sandbox: Arc<dyn GitSandbox>,
    ) -> Result<Vec<u8>> {
        let (manager, lease) = self.lease()?;
        let cwd = dunce::canonicalize(cwd)?;
        block_on_context_task(async move {
            let approval = GitApproval {
                lease_id: lease.lease_id.clone(),
                owner_id: lease.owner_id.clone(),
                task_id: lease.task_id.clone(),
                argv: argv.clone(),
            };
            let request = GitRequest {
                lease: &lease,
                cwd: &cwd,
                argv: &argv,
            };
            // Nothing is copied for a sandbox that cannot run, so a refused call starts no Git.
            let store = match sandbox.supports_process_tree(&request) {
                true => super::os_sandbox::Store::of(&lease).ok(),
                false => None,
            };
            // What an earlier call left is copied first, so this one sees what the branch names.
            if let Some(store) = &store {
                super::objects::promote(store).await.context(NOT_COPIED)?;
            }
            let output = invoke(&manager, request, Some(approval), sandbox.as_ref()).await;
            if let Some(store) = &store {
                super::objects::promote(store).await.context(NOT_COPIED)?;
            }
            output
        })
    }
}
