//! Native Git boundary. Local repository maintenance uses the crate-private
//! runner. Task operations require an exact approval and an admitted sandbox.
use crate::runtime::{
    block_on_context_task,
    command::{kill_process_group, supervise},
};
use anyhow::{Context, Result, ensure};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

pub mod admission;
mod delegated;
mod objects;
mod os_sandbox;
mod sandbox;
mod tool;
pub(crate) use delegated::Delegated;
pub(crate) use os_sandbox::OsSandbox;
pub use sandbox::{GitApproval, GitRequest, GitSandbox, invoke};
pub(crate) use tool::GitTool;
#[cfg(test)]
mod tests;

const OUTPUT_LIMIT: u64 = 8 * 1024 * 1024;
pub(crate) const TIMEOUT: Duration = Duration::from_secs(60);

/// How many Git processes were started in each folder.
#[cfg(test)]
static STARTED: std::sync::Mutex<std::collections::BTreeMap<PathBuf, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
pub(crate) fn started(cwd: &Path) -> usize {
    STARTED.lock().unwrap().get(cwd).copied().unwrap_or(0)
}

fn command(cwd: &Path, args: &[OsString]) -> Result<Command> {
    #[cfg(test)]
    {
        *STARTED.lock().unwrap().entry(cwd.into()).or_default() += 1;
    }
    Ok(process(
        &which::which("git").context("Git executable missing")?,
        cwd,
        args,
    ))
}

fn process(exe: &Path, cwd: &Path, args: &[OsString]) -> Command {
    let mut command = Command::new(exe);
    command
        .current_dir(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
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

    command
}

struct Running(Child, Option<u32>);

impl Drop for Running {
    fn drop(&mut self) {
        if self.1.is_some() {
            kill_process_group(self.1);
            let _ = self.0.start_kill();
        }
    }
}

async fn bounded(stream: impl AsyncRead + Unpin) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream
        .take(OUTPUT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .await?;
    ensure!(
        bytes.len() as u64 <= OUTPUT_LIMIT,
        "Git output exceeds limit"
    );
    Ok(bytes)
}

async fn collect(child: Child, limit: Duration) -> Result<Output> {
    let pid = child.id();
    let mut running = Running(child, pid);
    let stdout = running.0.stdout.take().context("Git stdout unavailable")?;
    let stderr = running.0.stderr.take().context("Git stderr unavailable")?;
    let pipes = async { tokio::try_join!(bounded(stdout), bounded(stderr)) };
    let (stop, cancel) = tokio::sync::oneshot::channel();
    // Dropping the caller closes the stop channel. The supervisor still owns
    // the process and both readers until cleanup finishes.
    let mut capture = tokio::spawn(async move {
        let (status, (stdout, stderr)) = supervise(&mut running.0, cancel, pipes).await?;
        running.1.take();
        Ok(Output {
            stdout,
            stderr,
            status,
        })
    });
    match tokio::time::timeout(limit, &mut capture).await {
        Ok(result) => result?,
        Err(_) => {
            drop(stop);
            let _ = capture.await;
            Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into())
        }
    }
}

pub(crate) async fn capture(
    cwd: &Path,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    limit: Duration,
) -> Result<Output> {
    let start = std::time::Instant::now();
    if limit.is_zero() {
        return Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into());
    }
    let args = args
        .into_iter()
        .map(|s| s.as_ref().to_owned())
        .collect::<Vec<_>>();
    let child = command(cwd, &args)?
        .spawn()
        .context("failed to execute native Git")?;
    let result = collect(child, limit.saturating_sub(start.elapsed())).await?;
    // The timer can wake after a ready pipe on a coarse clock.
    if start.elapsed() >= limit {
        return Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into());
    }
    Ok(result)
}

pub(crate) fn checked(output: Output) -> Result<Vec<u8>> {
    // Hook diagnostics and arguments can contain credentials.
    ensure!(
        output.status.success(),
        "native Git returned {}",
        output.status
    );
    Ok(output.stdout)
}

pub(crate) fn output(
    cwd: &Path,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<Output> {
    let cwd = cwd.to_owned();
    let args = args
        .into_iter()
        .map(|s| s.as_ref().to_owned())
        .collect::<Vec<_>>();
    block_on_context_task(async move { capture(&cwd, args, TIMEOUT).await })
}

pub(crate) fn run(
    cwd: &Path,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<Vec<u8>> {
    checked(output(cwd, args)?)
}

pub(crate) fn root(cwd: &Path) -> Result<PathBuf> {
    dunce::canonicalize(directory(cwd, &["rev-parse", "--show-toplevel"])?)
        .context("invalid worktree root")
}

/// Output of one line, without its line end.
pub(crate) fn one_line(bytes: &[u8]) -> &[u8] {
    let line = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    #[cfg(windows)]
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    line
}

pub(crate) fn directory(cwd: &Path, args: &[&str]) -> Result<PathBuf> {
    path_from_bytes(one_line(&run(cwd, args)?))
}

pub(crate) fn text(cwd: &Path, args: &[&str]) -> Result<String> {
    let output = run(cwd, args)?;
    Ok(std::str::from_utf8(one_line(&output))
        .context("Git returned non-UTF-8 identity")?
        .to_owned())
}

pub(crate) fn identity(cwd: &Path) -> Result<(PathBuf, PathBuf)> {
    let root = root(cwd)?;
    let common = directory(
        cwd,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Ok((root, dunce::canonicalize(common)?))
}

pub(crate) fn head(cwd: &Path) -> Result<String> {
    text(cwd, &["rev-parse", "--verify", "HEAD^{commit}"])
}

#[cfg(unix)]
pub(crate) fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Ok(PathBuf::from(OsStr::from_bytes(bytes)))
}

#[cfg(not(unix))]
pub(crate) fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf> {
    Ok(PathBuf::from(std::str::from_utf8(bytes)?))
}
