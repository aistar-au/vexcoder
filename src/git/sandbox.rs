use super::{TIMEOUT, checked, collect, command};
use crate::runtime::worktree_lease::{LeaseLifecycle, WorktreeLease, WorktreeLeaseManager};
use anyhow::{Context, Result, ensure};
use std::ffi::OsString;
use std::path::Path;
use tokio::process::{Child, Command};

/// Issued by the approval owner for a single invocation. Consumed by invoke.
pub struct GitApproval {
    pub lease_id: String,
    pub owner_id: String,
    pub task_id: String,
    pub argv: Vec<OsString>,
}

pub struct GitRequest<'a> {
    pub lease: &'a WorktreeLease,
    /// The folder Git starts in. It is the leased worktree or a folder inside it.
    pub cwd: &'a Path,
    pub argv: &'a [OsString],
}

/// Admission must cover Git and every helper, hook and signing subprocess.
/// The command already owns cwd, process group, pipes and environment.
pub trait GitSandbox: Send + Sync {
    fn supports_process_tree(&self, request: &GitRequest<'_>) -> bool;
    fn spawn(&self, request: &GitRequest<'_>, command: Command) -> Result<Child>;
}

/// No fallback to a host spawn when the requested policy is unavailable.
pub async fn invoke(
    manager: &WorktreeLeaseManager,
    request: GitRequest<'_>,
    approval: Option<GitApproval>,
    sandbox: &dyn GitSandbox,
) -> Result<Vec<u8>> {
    let approval = approval.context("Git approval missing")?;
    let lease = request.lease;
    // Paths are literal in every call but a commit, which takes none.
    let operation = request
        .argv
        .iter()
        .find(|arg| *arg != "--literal-pathspecs");
    ensure!(
        lease.lifecycle == LeaseLifecycle::Active
            && approval.task_id == lease.task_id
            && approval.owner_id == lease.owner_id
            && approval.lease_id == lease.lease_id
            && approval.argv == request.argv
            && matches!(
                operation.and_then(|op| op.to_str()),
                Some(
                    "status"
                        | "diff"
                        | "log"
                        | "show"
                        | "add"
                        | "commit"
                        | "rev-parse"
                        | "ls-files"
                        | "write-tree"
                )
            ),
        "Git approval scope mismatch"
    );
    ensure!(
        request.cwd.starts_with(&lease.path),
        "Git folder is outside the leased worktree"
    );
    ensure!(
        sandbox.supports_process_tree(&request),
        "Git sandbox policy unsupported"
    );
    ensure!(
        manager.load(&lease.task_id)? == *lease,
        "Git lease mismatch"
    );
    let child = sandbox.spawn(&request, command(request.cwd, request.argv)?)?;
    checked(collect(child, TIMEOUT).await?)
}
