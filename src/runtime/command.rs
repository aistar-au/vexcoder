use anyhow::{Context, Result};
#[cfg(not(windows))]
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

fn validate_working_dir(working_dir: &Path) -> Result<()> {
    if !working_dir.exists() {
        anyhow::bail!(
            "working directory does not exist: {}",
            working_dir.display()
        );
    }
    if !working_dir.is_dir() {
        anyhow::bail!(
            "working directory is not a directory: {}",
            working_dir.display()
        );
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn kill_process_group(pid: Option<u32>) {
    if let Some(raw_pid) = pid {
        let pgid = format!("-{raw_pid}");
        let _ = std::process::Command::new("kill")
            .args(["-9", "--", &pgid])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(windows)]
pub(crate) fn kill_process_group(pid: Option<u32>) {
    if let Some(raw_pid) = pid {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &raw_pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(all(not(unix), not(windows)))]
pub(crate) fn kill_process_group(_pid: Option<u32>) {}

pub struct CommandRequest {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
}

/// The one place that hands a text to a shell. Callers must have asked for a shell.
pub(crate) fn shell_command_request(command: String, working_dir: PathBuf) -> CommandRequest {
    if cfg!(windows) {
        CommandRequest {
            program: "cmd".to_string(),
            args: vec!["/C".to_string(), command],
            working_dir: Some(working_dir),
        }
    } else {
        CommandRequest {
            program: "sh".to_string(),
            args: vec!["-c".to_string(), command],
            working_dir: Some(working_dir),
        }
    }
}

pub struct CommandResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub struct OutputChunk {
    pub stream: StreamKind,
    pub text: String,
}

pub enum StreamKind {
    Stdout,
    Stderr,
}

pub(crate) fn format_command_session_started(command: &str, pid: Option<u32>) -> String {
    match pid {
        Some(pid) => format!("[command session started pid={pid}] {command}"),
        None => format!("[command session started] {command}"),
    }
}

pub(crate) fn format_command_session_exit(exit_code: i32) -> String {
    format!("[command session exit: {exit_code}]")
}

pub(crate) fn format_command_session_cancelled() -> String {
    "[command session cancelled]".to_string()
}

pub(crate) fn format_command_session_output(chunk: OutputChunk) -> Vec<String> {
    chunk
        .text
        .lines()
        .map(|line| match &chunk.stream {
            StreamKind::Stdout => line.to_string(),
            StreamKind::Stderr => format!("[stderr] {line}"),
        })
        .collect()
}

pub struct CommandHandle {
    cancel_tx: Option<oneshot::Sender<()>>,
    pid: Option<u32>,
    completion_rx: Option<oneshot::Receiver<Result<CommandResult>>>,
}

impl CommandHandle {
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// Request asynchronous cleanup. Dropping the handle also wakes the runner.
    /// Returning here or receiving a pulse completion does not confirm process exit.
    /// The runner waits for the direct child. Group or tree termination is best
    /// effort and detached descendants can survive. Use `wait` to observe child exit.
    pub fn cancel(&mut self) -> Result<()> {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
        Ok(())
    }

    pub async fn wait(mut self) -> Result<CommandResult> {
        let rx = self
            .completion_rx
            .take()
            .context("command session completion receiver missing")?;
        rx.await
            .context("command session completion channel dropped")?
    }

    #[cfg(test)]
    pub fn is_consumed(&self) -> bool {
        self.cancel_tx.is_none()
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UnsupportedCapability {
    #[error("Windows agent PTY is unavailable under the restricted standard-stream policy")]
    WindowsAgentPty,
    #[error("Agent PTY denied by the requested standard-stream policy")]
    PolicyDenied,
}

pub struct PtySession {
    reader: Box<dyn Read + Send>,
    _pty_process: Box<dyn portable_pty::Child + Send>,
}

pub trait CommandRunner: Send + Sync {
    fn run_one_shot(
        &self,
        req: CommandRequest,
    ) -> impl std::future::Future<Output = Result<CommandResult>> + Send;
    fn run_streaming(
        &self,
        req: CommandRequest,
        tx: tokio::sync::mpsc::Sender<OutputChunk>,
    ) -> impl std::future::Future<Output = Result<CommandHandle>> + Send;
    fn cancel(&self, handle: CommandHandle)
    -> impl std::future::Future<Output = Result<()>> + Send;
    fn attach_pty(&self, req: CommandRequest) -> Result<PtySession>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PtyPolicy {
    PlatformDefault,
    PipesOnly,
}

pub struct DefaultCommandRunner {
    pty_policy: PtyPolicy,
}

impl DefaultCommandRunner {
    pub fn new() -> Self {
        Self::with_pty_policy(PtyPolicy::PlatformDefault)
    }

    pub fn with_pty_policy(pty_policy: PtyPolicy) -> Self {
        Self { pty_policy }
    }

    fn admit_pty<T>(&self, launch: impl FnOnce() -> Result<T>) -> Result<T> {
        if cfg!(windows) {
            return Err(UnsupportedCapability::WindowsAgentPty.into());
        }
        if self.pty_policy == PtyPolicy::PipesOnly {
            return Err(UnsupportedCapability::PolicyDenied.into());
        }
        launch()
    }
}

impl Default for DefaultCommandRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandRunner for DefaultCommandRunner {
    async fn run_one_shot(&self, req: CommandRequest) -> Result<CommandResult> {
        let mut command = Command::new(&req.program);
        command.args(&req.args);
        if let Some(working_dir) = &req.working_dir {
            validate_working_dir(working_dir)?;
            command.current_dir(working_dir);
        }
        command.stdin(Stdio::null()).kill_on_drop(true);
        let output = command
            .output()
            .await
            .with_context(|| format!("Failed to call command: {}", req.program))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        Ok(CommandResult {
            exit_code,
            stdout,
            stderr,
        })
    }

    async fn run_streaming(
        &self,
        req: CommandRequest,
        tx: tokio::sync::mpsc::Sender<OutputChunk>,
    ) -> Result<CommandHandle> {
        let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
        let (completion_tx, completion_rx) = oneshot::channel::<Result<CommandResult>>();

        let mut command = Command::new(&req.program);
        command.args(&req.args);
        if let Some(working_dir) = &req.working_dir {
            validate_working_dir(working_dir)?;
            command.current_dir(working_dir);
        }

        #[cfg(unix)]
        command.process_group(0);

        let mut process = command
            .stdin(Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("Failed to spawn command: {}", req.program))?;
        let pid = process.id();

        let stdout = process.stdout.take().context("Failed to capture stdout")?;
        let stderr = process.stderr.take().context("Failed to capture stderr")?;

        let tx_stdout = tx.clone();
        let stdout_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if tx_stdout
                    .send(OutputChunk {
                        stream: StreamKind::Stdout,
                        text: line + "\n",
                    })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });

        let tx_stderr = tx;
        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if tx_stderr
                    .send(OutputChunk {
                        stream: StreamKind::Stderr,
                        text: line + "\n",
                    })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });

        tokio::spawn(async move {
            let (cancelled, wait_result) = tokio::select! {
                _ = cancel_rx => {
                    kill_process_group(pid);
                    let _ = process.kill().await;
                    (true, process.wait().await)
                }
                result = process.wait() => (false, result),
            };

            if cancelled {
                stdout_task.abort();
                stderr_task.abort();
            }

            let _ = stdout_task.await;
            let _ = stderr_task.await;
            let result = wait_result
                .map(|status| CommandResult {
                    exit_code: status.code().unwrap_or(-1),
                    stdout: String::new(),
                    stderr: String::new(),
                })
                .with_context(|| format!("Failed to wait on command: {}", req.program));
            let _ = completion_tx.send(result);
        });

        Ok(CommandHandle {
            cancel_tx: Some(cancel_tx),
            pid,
            completion_rx: Some(completion_rx),
        })
    }

    async fn cancel(&self, mut handle: CommandHandle) -> Result<()> {
        handle.cancel()
    }

    fn attach_pty(&self, req: CommandRequest) -> Result<PtySession> {
        self.admit_pty(|| {
            #[cfg(windows)]
            {
                let _ = req;
                Err(UnsupportedCapability::WindowsAgentPty.into())
            }
            #[cfg(not(windows))]
            open_native_pty(req)
        })
    }
}

#[cfg(not(windows))]
fn open_native_pty(req: CommandRequest) -> Result<PtySession> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .context("Failed to open PTY")?;

    let mut cmd = CommandBuilder::new(&req.program);
    for arg in &req.args {
        cmd.arg(arg);
    }
    if let Some(working_dir) = &req.working_dir {
        validate_working_dir(working_dir)?;
        cmd.cwd(working_dir);
    }
    let pty_process = pair
        .slave
        .spawn_command(cmd)
        .context("Failed to spawn command in PTY")?;

    let reader = pair
        .master
        .try_clone_reader()
        .context("Failed to clone reader")?;

    Ok(PtySession {
        reader,
        _pty_process: pty_process,
    })
}

impl PtySession {
    pub fn read_output(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.reader.read(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo_request() -> CommandRequest {
        if cfg!(windows) {
            CommandRequest {
                program: "cmd".into(),
                args: vec!["/C".into(), "echo".into(), "hello".into()],
                working_dir: None,
            }
        } else {
            CommandRequest {
                program: "echo".into(),
                args: vec!["hello".into()],
                working_dir: None,
            }
        }
    }

    fn long_running_request() -> CommandRequest {
        if cfg!(windows) {
            CommandRequest {
                program: "cmd".into(),
                args: vec![
                    "/C".into(),
                    "ping".into(),
                    "-n".into(),
                    "30".into(),
                    "127.0.0.1".into(),
                ],
                working_dir: None,
            }
        } else {
            CommandRequest {
                program: "sleep".into(),
                args: vec!["30".into()],
                working_dir: None,
            }
        }
    }

    #[tokio::test]
    async fn test_command_runner_one_shot_captures_exit_code_and_stdout() {
        let runner = DefaultCommandRunner::new();
        let req = echo_request();
        let result = runner.run_one_shot(req).await.expect("run failed");
        assert_eq!(result.exit_code, 0);
        assert!(result.stdout.contains("hello"));
    }

    #[tokio::test]
    async fn test_command_runner_cancel_transitions_to_cancelling() {
        let runner = DefaultCommandRunner::new();

        let (tx, _rx) = tokio::sync::mpsc::channel(16);
        let req = long_running_request();

        let handle = runner.run_streaming(req, tx).await.expect("spawn failed");
        assert!(!handle.is_consumed());

        let result =
            tokio::time::timeout(tokio::time::Duration::from_secs(2), runner.cancel(handle)).await;

        assert!(result.is_ok(), "cancel must complete within 2 seconds");
        assert!(result.unwrap().is_ok(), "cancel must not error");
    }

    #[tokio::test]
    async fn test_command_runner_cancelled_handle_wait_completes_promptly() {
        let runner = DefaultCommandRunner::new();
        let (tx, _rx) = tokio::sync::mpsc::channel(16);
        let req = long_running_request();

        let mut handle = runner.run_streaming(req, tx).await.expect("spawn failed");
        handle.cancel().expect("cancel should not error");

        let result = tokio::time::timeout(tokio::time::Duration::from_secs(5), handle.wait()).await;

        assert!(
            result.is_ok(),
            "cancelled command wait must complete promptly"
        );
        assert!(
            result.unwrap().is_ok(),
            "cancelled command wait must not error"
        );
    }

    #[tokio::test]
    async fn test_streaming_command_reports_pid_and_exit_code() {
        let runner = DefaultCommandRunner::new();
        let req = echo_request();
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let handle = runner
            .run_streaming(req, tx)
            .await
            .expect("streaming run failed");
        assert!(handle.pid().is_some());
        let mut collected = String::new();
        while let Some(chunk) = rx.recv().await {
            collected.push_str(&chunk.text);
        }
        let result = handle.wait().await.expect("wait failed");
        assert_eq!(result.exit_code, 0);
        assert!(
            collected.contains("hello"),
            "expected 'hello' in streamed output, got: {collected}"
        );
    }
}

#[cfg(all(test, any(unix, windows)))]
mod restricted_pty {
    use super::*;
    use std::net::TcpListener;

    #[tokio::test]
    async fn rejects_before_launch_and_keeps_pipes_separate() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("launched");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        #[cfg(windows)]
        let request = || CommandRequest {
            program: "powershell.exe".into(),
            args: vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                format!(
                    "$ErrorActionPreference='Stop'; Set-Content launched yes; \
                     $client=[System.Net.Sockets.TcpClient]::new('127.0.0.1',{port}); \
                     $client.Dispose(); [Console]::Out.Write('out-marker'); \
                     [Console]::Error.Write('err-marker')"
                ),
            ],
            working_dir: Some(dir.path().to_owned()),
        };
        #[cfg(unix)]
        let request = || CommandRequest {
            program: "bash".into(),
            args: vec![
                "--noprofile".into(),
                "--norc".into(),
                "-ec".into(),
                format!(
                    "echo yes > launched; echo ping > /dev/tcp/127.0.0.1/{port}; printf out-marker; printf err-marker >&2"
                ),
            ],
            working_dir: Some(dir.path().to_owned()),
        };
        #[cfg(unix)]
        let (runner, reason) = (
            DefaultCommandRunner::with_pty_policy(PtyPolicy::PipesOnly),
            UnsupportedCapability::PolicyDenied,
        );
        #[cfg(windows)]
        let (runner, reason) = (
            DefaultCommandRunner::new(),
            UnsupportedCapability::WindowsAgentPty,
        );
        let mut launches = 0;
        let mut launch = || {
            launches += 1;
            Ok(())
        };
        let denied = runner.admit_pty(&mut launch).unwrap_err();
        assert_eq!(
            denied.downcast_ref::<UnsupportedCapability>(),
            Some(&reason)
        );
        assert_eq!(launches, 0);
        #[cfg(unix)]
        {
            DefaultCommandRunner::new()
                .admit_pty(|| {
                    launches += 1;
                    Ok(())
                })
                .unwrap();
            assert_eq!(launches, 1);
        }
        let Err(error) = runner.attach_pty(request()) else {
            panic!("restricted PTY request returned a session")
        };
        assert_eq!(error.downcast_ref::<UnsupportedCapability>(), Some(&reason));
        assert!(!marker.exists());
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );

        // The same workload through pipes must exercise both side effects.
        let result = runner.run_one_shot(request()).await.unwrap();
        assert_eq!(result.exit_code, 0, "{}", result.stderr);
        assert_eq!(result.stdout, "out-marker");
        assert_eq!(result.stderr, "err-marker");
        assert!(marker.is_file());
        listener.accept().unwrap();
    }
}
