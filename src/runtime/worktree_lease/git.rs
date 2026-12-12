use crate::git::path_from_bytes;
pub(super) use crate::git::{head, identity, run, text};
use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};

pub(super) fn registered(cwd: &Path, path: &Path) -> Result<bool> {
    Ok(worktrees(cwd)?.iter().any(|w| w.path == path))
}

#[derive(Default)]
pub(super) struct Registration {
    pub path: PathBuf,
    pub branch: String,
    pub locked: Option<String>,
}

pub(super) fn worktrees(cwd: &Path) -> Result<Vec<Registration>> {
    let output = run(cwd, ["worktree", "list", "--porcelain", "-z"])?;
    parse_worktrees(&output)
}

pub(super) fn parse_worktrees(output: &[u8]) -> Result<Vec<Registration>> {
    let mut records = Vec::new();
    let mut current = Registration::default();
    for field in output.split(|b| *b == 0) {
        if field.is_empty() {
            if !current.path.as_os_str().is_empty() {
                records.push(std::mem::take(&mut current));
            }
        } else if let Some(path) = field.strip_prefix(b"worktree ") {
            current.path = path_from_bytes(path)?;
        } else if let Some(branch) = field.strip_prefix(b"branch ") {
            current.branch = String::from_utf8(branch.to_vec())?;
        } else if field == b"locked" {
            current.locked = Some(String::new());
        } else if let Some(reason) = field.strip_prefix(b"locked ") {
            current.locked = Some(String::from_utf8(reason.to_vec())?);
        }
    }
    ensure!(
        current.path.as_os_str().is_empty(),
        "incomplete Git worktree registration"
    );
    Ok(records)
}
