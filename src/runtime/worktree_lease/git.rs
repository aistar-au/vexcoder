use anyhow::{Context, Result, ensure};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn run<I, S>(cwd: &Path, args: I) -> Result<Vec<u8>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = Command::new("git");
    command.current_dir(cwd).args(args);
    // Hook environments must not redirect operations to the invoking repository.
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_NAMESPACE",
        "GIT_SHALLOW_FILE",
        "GIT_IMPLICIT_WORK_TREE",
    ] {
        command.env_remove(key);
    }
    let output = command.output().context("failed to execute native Git")?;
    // Do not echo arguments or hook/credential output into task evidence.
    ensure!(
        output.status.success(),
        "native Git returned {}",
        output.status
    );
    Ok(output.stdout)
}

pub(super) fn text(cwd: &Path, args: &[&str]) -> Result<String> {
    let output = run(cwd, args)?;
    let line = output.strip_suffix(b"\n").unwrap_or(&output);
    #[cfg(windows)]
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    Ok(std::str::from_utf8(line)
        .context("Git returned non-UTF-8 identity")?
        .to_owned())
}

pub(super) fn identity(cwd: &Path) -> Result<(PathBuf, PathBuf)> {
    let root = text(cwd, &["rev-parse", "--show-toplevel"])?;
    let common = text(
        cwd,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Ok((dunce::canonicalize(root)?, dunce::canonicalize(common)?))
}

pub(super) fn head(cwd: &Path) -> Result<String> {
    text(cwd, &["rev-parse", "--verify", "HEAD^{commit}"])
}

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

#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Ok(PathBuf::from(OsStr::from_bytes(bytes)))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf> {
    Ok(PathBuf::from(std::str::from_utf8(bytes)?))
}
