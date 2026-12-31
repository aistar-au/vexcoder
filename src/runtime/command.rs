use anyhow::{Context, Result};
#[cfg(not(windows))]
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncRead, AsyncReadExt};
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
    signal_group(pid, "-9");
}

#[cfg(unix)]
fn signal_group(pid: Option<u32>, signal: &str) -> bool {
    let Some(pid) = pid else { return false };
    std::process::Command::new("/bin/kill")
        .args([signal, "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(unix)]
async fn stop_group(
    process: &mut tokio::process::Child,
    pid: Option<u32>,
) -> std::io::Result<std::process::ExitStatus> {
    use tokio::time::{Duration, sleep, timeout};
    if signal_group(pid, "-TERM") {
        let finish = async {
            let status = process.wait().await?;
            // A command can exit while another member still owns a pipe.
            let mut pause = Duration::from_millis(20);
            while signal_group(pid, "-0") {
                sleep(pause).await;
                pause = (pause * 2).min(Duration::from_millis(500));
            }
            Ok(status)
        };
        if let Ok(status) = timeout(Duration::from_secs(5), finish).await {
            return status;
        }
    }
    kill_process_group(pid);
    let _ = process.start_kill();
    process.wait().await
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

pub struct CommandResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub struct OutputChunk {
    pub stream: StreamKind,
    pub text: String,
}

#[derive(Clone, Copy)]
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

#[derive(Clone, Copy)]
pub(crate) enum CommandStop {
    Deadline,
    Cancelled,
}

pub struct CommandHandle {
    cancel_tx: Option<oneshot::Sender<()>>,
    pid: Option<u32>,
    completion_rx: Option<oneshot::Receiver<Result<Capture>>>,
}

impl CommandHandle {
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    pub fn cancel(&mut self) -> Result<()> {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
        Ok(())
    }

    pub async fn wait(self) -> Result<CommandResult> {
        Ok(self.capture().await?.result)
    }

    pub(crate) async fn capture(mut self) -> Result<Capture> {
        let rx = self
            .completion_rx
            .take()
            .context("command session completion receiver missing")?;
        rx.await
            .context("command session completion channel dropped")?
    }

    pub(crate) async fn capture_until(
        mut self,
        limit: std::time::Duration,
        cancelled: &tokio_util::sync::CancellationToken,
    ) -> (Result<Capture>, Option<CommandStop>) {
        let signal = self.cancel_tx.take();
        let result = self.capture();
        tokio::pin!(result);
        let stop = tokio::select! {
            biased;
            result = &mut result => return (result, None),
            _ = cancelled.cancelled() => CommandStop::Cancelled,
            _ = tokio::time::sleep(limit) => CommandStop::Deadline,
        };
        drop(signal);
        (result.await, Some(stop))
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
    fn run_with_timeout(
        &self,
        req: CommandRequest,
        limit: std::time::Duration,
    ) -> impl std::future::Future<
        Output = Result<Result<CommandResult>, tokio::time::error::Elapsed>,
    > + Send {
        tokio::time::timeout(limit, self.run_one_shot(req))
    }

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

    pub(crate) async fn run_one_shot_until(
        &self,
        req: CommandRequest,
        limit: std::time::Duration,
        cancelled: &tokio_util::sync::CancellationToken,
    ) -> (Result<CommandResult>, Option<CommandStop>) {
        let handle = match start_command(req, None) {
            Ok(handle) => handle,
            Err(error) => return (Err(error), None),
        };
        let (result, stop) = handle.capture_until(limit, cancelled).await;
        (result.map(|capture| capture.result), stop)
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

const DEFAULT_MAX_COMMAND_OUTPUT_BYTES: usize = 50 * 1024;

fn max_command_output_bytes() -> usize {
    std::env::var("VEX_MAX_COMMAND_OUTPUT_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_MAX_COMMAND_OUTPUT_BYTES)
}

pub(crate) struct Capture {
    pub result: CommandResult,
    pub totals: [usize; 2],
    pub cap: usize,
}

async fn drain(
    mut pipe: impl AsyncRead + Unpin,
    tx: Option<tokio::sync::mpsc::Sender<OutputChunk>>,
    stream: StreamKind,
    cap: usize,
) -> std::io::Result<(String, usize)> {
    let mut total = 0;
    let mut tail = std::collections::VecDeque::new();
    let mut buf = [0u8; 8192];
    let mut preview = Vec::new();
    loop {
        let n = pipe.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        total += n;
        let bytes = &buf[n.saturating_sub(cap)..n];
        tail.drain(..(tail.len() + bytes.len()).saturating_sub(cap));
        tail.extend(bytes.iter().copied());
        if let Some(sender) = &tx {
            preview.extend_from_slice(&buf[..n]);
            // An invalid byte can precede a partial character in the same read.
            let mut end = preview.len();
            let mut rest = preview.as_slice();
            while let Err(error) = std::str::from_utf8(rest) {
                rest = &rest[error.valid_up_to()..];
                let Some(len) = error.error_len() else {
                    end -= rest.len();
                    break;
                };
                rest = &rest[len..];
            }
            if end > 0 {
                if let Ok(slot) = sender.try_reserve() {
                    slot.send(OutputChunk {
                        stream,
                        text: String::from_utf8_lossy(&preview[..end]).into_owned(),
                    });
                }
                preview.drain(..end);
            }
        }
    }
    if !preview.is_empty()
        && let Some(sender) = tx
    {
        let _ = sender.try_send(OutputChunk {
            stream,
            text: String::from_utf8_lossy(&preview).into_owned(),
        });
    }
    Ok((
        String::from_utf8_lossy(tail.make_contiguous()).into_owned(),
        total,
    ))
}

pub(crate) async fn supervise<T>(
    process: &mut tokio::process::Child,
    cancel_rx: oneshot::Receiver<()>,
    pipes: impl std::future::Future<Output = Result<T>>,
) -> Result<(std::process::ExitStatus, T)> {
    let pid = process.id();
    let wait = async {
        tokio::select! {
            _ = cancel_rx => {
                #[cfg(unix)]
                { stop_group(process, pid).await }
                #[cfg(not(unix))]
                {
                    kill_process_group(pid);
                    let _ = process.start_kill();
                    process.wait().await
                }
            }
            result = process.wait() => result,
        }
        .context("Failed to wait on command")
    };
    collect_output_after_exit(wait, pipes).await
}

pub(crate) async fn collect_output_after_exit<T, U>(
    wait: impl std::future::Future<Output = Result<T>>,
    read: impl std::future::Future<Output = Result<U>>,
) -> Result<(T, U)> {
    tokio::pin!(wait, read);
    // Another process may still have a copy of either pipe after exit.
    tokio::select! {
        status = &mut wait => {
            let status = status?;
            let output = tokio::time::timeout(std::time::Duration::from_secs(5), read)
                .await
                .context("Command output is incomplete. A pipe stayed open for 5s after exit.")??;
            Ok((status, output))
        }
        output = &mut read => {
            let output = output?;
            Ok((wait.await?, output))
        }
    }
}

fn start_command(
    req: CommandRequest,
    tx: Option<tokio::sync::mpsc::Sender<OutputChunk>>,
) -> Result<CommandHandle> {
    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
    let (completion_tx, completion_rx) = oneshot::channel::<Result<Capture>>();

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

    let cap = max_command_output_bytes();
    tokio::spawn(async move {
        let pipes = async move {
            let (stdout, stderr) = tokio::join!(
                drain(stdout, tx.clone(), StreamKind::Stdout, cap),
                drain(stderr, tx, StreamKind::Stderr, cap)
            );
            Ok((
                stdout.context("Failed to read command output")?,
                stderr.context("Failed to read command diagnostics")?,
            ))
        };
        let result = async {
            let output = supervise(&mut process, cancel_rx, pipes).await;
            // A command can exit while a process in its group still owns a pipe.
            // End that group before reporting incomplete output.
            #[cfg(unix)]
            if output.is_err() {
                kill_process_group(pid);
            }
            let (status, ((stdout, out), (stderr, err))) = output?;
            let exit_code = status.code().unwrap_or(-1);
            Ok(Capture {
                result: CommandResult {
                    exit_code,
                    stdout,
                    stderr,
                },
                totals: [out, err],
                cap,
            })
        }
        .await;
        let _ = completion_tx.send(result);
    });
    Ok(CommandHandle {
        cancel_tx: Some(cancel_tx),
        pid,
        completion_rx: Some(completion_rx),
    })
}

impl CommandRunner for DefaultCommandRunner {
    async fn run_one_shot(&self, req: CommandRequest) -> Result<CommandResult> {
        start_command(req, None)?.wait().await
    }
    async fn run_with_timeout(
        &self,
        req: CommandRequest,
        limit: std::time::Duration,
    ) -> Result<Result<CommandResult>, tokio::time::error::Elapsed> {
        let mut handle = match start_command(req, None) {
            Ok(handle) => handle,
            Err(error) => return Ok(Err(error)),
        };
        let cancel = handle.cancel_tx.take();
        let wait = handle.wait();
        tokio::pin!(wait);
        match tokio::time::timeout(limit, &mut wait).await {
            Ok(result) => Ok(result),
            Err(elapsed) => {
                // Retain the timeout reason while the supervisor finishes stopping the group.
                drop(cancel);
                let _ = wait.await;
                Err(elapsed)
            }
        }
    }

    async fn run_streaming(
        &self,
        req: CommandRequest,
        tx: tokio::sync::mpsc::Sender<OutputChunk>,
    ) -> Result<CommandHandle> {
        start_command(req, Some(tx))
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

#[cfg(test)]
mod cleanup;
