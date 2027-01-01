use anyhow::Result;
use std::fs;
use std::path::Path;
use tokio::time::Duration;

use crate::runtime::text_util::truncate_tail_bytes;
use crate::runtime::{CommandRequest, CommandRunner, SandboxDriver};

const DEFAULT_TIMEOUT_SECS: u64 = 60;
pub const VALIDATION_TAIL_BYTES: usize = 8_192;

const NOTICE_CHARS: usize = 300;

pub(super) fn bounded_notice(text: &str) -> String {
    let mut chars = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    let mut out: String = chars.by_ref().take(NOTICE_CHARS).collect();
    if chars.next().is_some() {
        out.pop();
        out.push('…');
    }
    out
}

// Cargo writes progress to stderr even when the test reports its failure on stdout.
fn first_diagnostic_line<'a>(stderr: &'a str, stdout: &'a str) -> Option<&'a str> {
    let mut fallback = None;
    let mut warning = false;
    for line in stderr
        .lines()
        .chain(stdout.lines())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if line.starts_with("warning:")
            || line.starts_with("warning[")
            || line.contains(": warning: ")
        {
            warning = true;
            continue;
        }
        // Skip the location, source excerpt and notes for the preceding warning.
        if warning
            && (["-->", ":::", "note:", "help:", "= "]
                .iter()
                .any(|prefix| line.starts_with(prefix))
                || line
                    .trim_start_matches(|c: char| c.is_ascii_digit() || c.is_whitespace())
                    .starts_with('|')
                || line
                    .split_once(char::is_whitespace)
                    .is_some_and(|(number, rest)| {
                        number.bytes().all(|c| c.is_ascii_digit())
                            && matches!(rest.split_whitespace().next(), Some("-" | "+"))
                    }))
        {
            continue;
        }
        warning = false;
        if line.starts_with("error: test failed, to rerun")
            || line.starts_with("test result: FAILED")
            || (line.starts_with("test ") && line.ends_with(" ... FAILED"))
        {
            fallback.get_or_insert(line);
            continue;
        }
        if [
            "Compiling ",
            "Checking ",
            "Finished ",
            "Running ",
            "Fresh ",
            "Building ",
            "Downloading ",
            "Downloaded ",
            "Updating ",
            "Blocking waiting for file lock",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
            || line == "failures:"
            || (line.starts_with("---- ") && line.ends_with(" stdout ----"))
            || (line.starts_with("test ")
                && (line.ends_with(" ... ok") || line.ends_with(" ... ignored")))
            || (line.starts_with("running ")
                && (line.ends_with(" test") || line.ends_with(" tests")))
        {
            continue;
        }
        return Some(line);
    }
    fallback
}

// Room for "Exit <code>. <count> checks failed. " and separators in a retry notice.
const RETRY_PREFIX_CHARS: usize = 40;

// A panic header ends with a colon. The message follows on the next lines.
fn first_diagnostic(stderr: &str, stdout: &str, label: &str) -> Option<String> {
    let line = first_diagnostic_line(stderr, stdout)?;
    let used = RETRY_PREFIX_CHARS + label.chars().count() + line.chars().count();
    let message = (line.contains(" panicked at ") && line.ends_with(':'))
        .then(|| {
            [stderr, stdout]
                .iter()
                .find_map(|text| text.split_once(line))
                .map(|(_, rest)| panic_message(rest, NOTICE_CHARS.saturating_sub(used)))
        })
        .flatten()
        .filter(|message| !message.is_empty());
    Some(match message {
        Some(message) => bounded_notice(&format!("{line} {message}")),
        None => bounded_notice(line),
    })
}

fn panic_message(rest: &str, room: usize) -> String {
    let lines: Vec<&str> = rest
        .lines()
        .map(str::trim)
        .take_while(|line| {
            !(line.starts_with("note: run with `RUST_BACKTRACE")
                || line.starts_with("stack backtrace:")
                || line.starts_with("---- ")
                || line.starts_with("test result: ")
                || *line == "failures:")
        })
        .filter(|line| !line.is_empty())
        .collect();
    let total: usize = lines.iter().map(|line| line.chars().count() + 1).sum();
    if total <= room {
        return lines.join(" ");
    }
    let shown = &lines[..lines.len().min(4)];
    let limit = room / shown.len().max(1);
    shown
        .iter()
        .map(|line| both_ends(line, limit.saturating_sub(1)))
        .collect::<Vec<_>>()
        .join(" ")
}

// The deciding part of a long value can be at either end.
fn both_ends(line: &str, limit: usize) -> String {
    let count = line.chars().count();
    if count <= limit {
        return line.to_string();
    }
    let kept = limit.saturating_sub(1);
    let tail = kept * 2 / 5;
    let head: String = line.chars().take(kept - tail).collect();
    let end: String = line.chars().skip(count - tail).collect();
    format!("{head}…{end}")
}

fn command_output(
    command: &ValidationCommand,
    output: crate::runtime::CommandResult,
) -> ValidationOutput {
    let first_diagnostic = first_diagnostic(&output.stderr, &output.stdout, &command.label);
    let (stdout_tail, stdout_tail_limited) =
        truncate_tail_bytes(&output.stdout, VALIDATION_TAIL_BYTES);
    let (stderr_tail, stderr_tail_limited) =
        truncate_tail_bytes(&output.stderr, VALIDATION_TAIL_BYTES);
    ValidationOutput {
        label: command.label.clone(),
        exit_code: output.exit_code,
        stop_reason: (output.exit_code < 0).then_some(ValidationStop::MissingExit),
        first_diagnostic,
        stdout_tail,
        stderr_tail,
        stdout_tail_limited,
        stderr_tail_limited,
    }
}

fn default_timeout_secs() -> u64 {
    DEFAULT_TIMEOUT_SECS
}

#[derive(Debug, Clone, Default)]
pub struct ValidationSuite {
    pub commands: Vec<ValidationCommand>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ValidationCommand {
    pub label: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ValidationResult {
    pub passed: bool,
    pub outputs: Vec<ValidationOutput>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, serde::Serialize, serde::Deserialize,
)]
pub enum ValidationStop {
    #[error("timed out after {seconds}s")]
    Timeout { seconds: u64 },
    #[error("runner error")]
    Runner,
    #[error("sandbox error")]
    Sandbox,
    #[error("invalid command")]
    InvalidCommand,
    #[error("no exit status")]
    MissingExit,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ValidationOutput {
    pub label: String,
    pub exit_code: i32,
    pub stop_reason: Option<ValidationStop>,
    pub first_diagnostic: Option<String>,
    pub stdout_tail: String,
    pub stderr_tail: String,
    pub stdout_tail_limited: bool,
    pub stderr_tail_limited: bool,
}

#[derive(serde::Deserialize)]
struct ValidateConfig {
    commands: Vec<ValidationCommand>,
}

impl ValidationOutput {
    fn diagnostic(&self) -> Option<String> {
        self.first_diagnostic
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| first_diagnostic(&self.stderr_tail, &self.stdout_tail, &self.label))
    }
}

impl ValidationResult {
    // Keep the retry message and the repeat count on the same command.
    pub(super) fn retry_failure(&self) -> Option<&ValidationOutput> {
        let mut failures = self.outputs.iter().filter(|output| output.exit_code != 0);
        let first = failures.next()?;
        if first.diagnostic().is_some() {
            return Some(first);
        }
        failures
            .find(|output| output.diagnostic().is_some())
            .or(Some(first))
    }
}

impl ValidationSuite {
    pub(crate) fn collect_outputs(&self, outputs: Vec<ValidationOutput>) -> ValidationResult {
        let passed = !self.commands.is_empty()
            && outputs.len() == self.commands.len()
            && self
                .commands
                .iter()
                .zip(&outputs)
                .all(|(required, output)| {
                    required.label == output.label
                        && output.stop_reason.is_none()
                        && output.exit_code == 0
                });
        ValidationResult { passed, outputs }
    }

    pub async fn run<R>(&self, runner: &R) -> Result<ValidationResult>
    where
        R: CommandRunner + ?Sized,
    {
        self.run_in_dir(runner, None).await
    }

    pub async fn run_in_dir<R>(
        &self,
        runner: &R,
        working_dir: Option<&Path>,
    ) -> Result<ValidationResult>
    where
        R: CommandRunner + ?Sized,
    {
        self.run_in_dir_with_sandbox(runner, &crate::runtime::PassthroughSandbox, working_dir)
            .await
    }

    pub async fn run_in_dir_with_sandbox<R, S>(
        &self,
        runner: &R,
        sandbox: &S,
        working_dir: Option<&Path>,
    ) -> Result<ValidationResult>
    where
        R: CommandRunner + ?Sized,
        S: SandboxDriver + ?Sized,
    {
        let mut outputs = Vec::with_capacity(self.commands.len());
        for command in &self.commands {
            outputs.push(run_validation_command(command, runner, sandbox, working_dir).await);
        }
        Ok(self.collect_outputs(outputs))
    }

    pub fn format_for_retry(&self, result: &ValidationResult) -> String {
        if result.passed {
            return "Validation passed. Exit 0.".into();
        }

        for output in &result.outputs {
            if let Some(reason) = output.stop_reason {
                if let ValidationStop::Timeout { seconds } = reason {
                    return bounded_notice(&format!(
                        "Validation timed out after {seconds}s. Check: {}.",
                        output.label
                    ));
                }
                let detail = output.first_diagnostic.as_deref().unwrap_or("");
                return bounded_notice(format!("{}. {reason}. {detail}", output.label).trim_end());
            }
        }

        let failures = result.outputs.iter().filter(|o| o.exit_code != 0).count();
        let Some(first) = result.retry_failure() else {
            return "Validation result missing.".into();
        };
        let diagnostic = first.diagnostic().unwrap_or_default();
        let noun = if failures == 1 { "check" } else { "checks" };
        bounded_notice(
            format!(
                "Exit {}. {failures} {noun} failed. {}. {diagnostic}",
                first.exit_code, first.label
            )
            .trim_end(),
        )
    }

    pub fn infer_from_repo(root: &Path) -> Self {
        let mut commands = Vec::new();
        let has_cargo = root.join("Cargo.toml").is_file();
        let has_package = root.join("package.json").is_file();

        if has_cargo {
            commands.push(ValidationCommand {
                label: "cargo check".to_string(),
                program: "cargo".to_string(),
                args: vec!["check".to_string()],
                timeout_secs: DEFAULT_TIMEOUT_SECS,
            });
            commands.push(ValidationCommand {
                label: "cargo test".to_string(),
                program: "cargo".to_string(),
                args: vec!["test".to_string()],
                timeout_secs: DEFAULT_TIMEOUT_SECS,
            });
        }

        if has_package {
            commands.push(ValidationCommand {
                label: "npm test".to_string(),
                program: "npm".to_string(),
                args: vec!["test".to_string()],
                timeout_secs: DEFAULT_TIMEOUT_SECS,
            });
        }

        if makefile_has_test_target(root) {
            commands.push(ValidationCommand {
                label: "make test".to_string(),
                program: "make".to_string(),
                args: vec!["test".to_string()],
                timeout_secs: DEFAULT_TIMEOUT_SECS,
            });
        }

        Self { commands }
    }

    pub(crate) fn for_task(root: &Path) -> Result<(Self, bool)> {
        let path = root.join(".vex/validate.toml");
        if !path.try_exists()? {
            return Ok((Self::infer_from_repo(root), false));
        }
        let config: ValidateConfig = toml::from_str(&fs::read_to_string(path)?)?;
        anyhow::ensure!(
            config
                .commands
                .iter()
                .all(|c| !c.label.trim().is_empty() && !c.program.trim().is_empty()),
            "Invalid validation command"
        );
        Ok((
            Self {
                commands: config.commands,
            },
            true,
        ))
    }

    pub fn load_or_infer(root: &Path) -> Self {
        let config_path = root.join(".vex/validate.toml");
        if config_path.is_file() {
            match fs::read_to_string(&config_path) {
                Ok(raw) => match load_validate_toml(&raw) {
                    Ok(commands) if !commands.is_empty() => return Self { commands },
                    Ok(_) => {
                        eprintln!(
                            "[validation] {} parsed but produced an empty command suite; falling back to inferred defaults",
                            config_path.display()
                        );
                    }
                    Err(err) => {
                        if !raw.trim().is_empty() {
                            eprintln!(
                                "[validation] failed to parse {}: {err:#}",
                                config_path.display()
                            );
                        }
                    }
                },
                Err(err) => {
                    eprintln!(
                        "[validation] failed to read {}: {err:#}",
                        config_path.display()
                    );
                }
            }
        }
        Self::infer_from_repo(root)
    }
}

async fn run_validation_command<R, S>(
    command: &ValidationCommand,
    runner: &R,
    sandbox: &S,
    working_dir: Option<&Path>,
) -> ValidationOutput
where
    R: CommandRunner + ?Sized,
    S: SandboxDriver + ?Sized,
{
    let timeout_secs = normalize_timeout(command.timeout_secs);

    let stopped = |reason: ValidationStop, detail: Option<String>| {
        let first_diagnostic = detail
            .as_deref()
            .and_then(|text| first_diagnostic(text, "", &command.label));
        let message = detail.unwrap_or_else(|| reason.to_string());
        let (stderr_tail, stderr_tail_limited) =
            truncate_tail_bytes(&message, VALIDATION_TAIL_BYTES);
        ValidationOutput {
            label: command.label.clone(),
            exit_code: -1,
            stop_reason: Some(reason),
            first_diagnostic,
            stdout_tail: String::new(),
            stderr_tail,
            stdout_tail_limited: false,
            stderr_tail_limited,
        }
    };
    if command.program.trim().is_empty() {
        return stopped(
            ValidationStop::InvalidCommand,
            Some("validation command program cannot be empty".into()),
        );
    }

    let base_request = CommandRequest {
        program: command.program.clone(),
        args: command.args.clone(),
        working_dir: working_dir.map(Path::to_path_buf),
    };
    let wrapped_request = match sandbox.wrap(base_request) {
        Ok(req) => req,
        Err(error) => return stopped(ValidationStop::Sandbox, Some(error.to_string())),
    };

    let result = runner
        .run_with_timeout(wrapped_request, Duration::from_secs(timeout_secs))
        .await;

    match result {
        Ok(Ok(result)) => command_output(command, result),
        Ok(Err(error)) => stopped(ValidationStop::Runner, Some(error.to_string())),
        Err(_) => stopped(
            ValidationStop::Timeout {
                seconds: timeout_secs,
            },
            None,
        ),
    }
}

fn normalize_timeout(timeout_secs: u64) -> u64 {
    if timeout_secs == 0 {
        DEFAULT_TIMEOUT_SECS
    } else {
        timeout_secs
    }
}

fn makefile_has_test_target(root: &Path) -> bool {
    let makefile = root.join("Makefile");
    if !makefile.is_file() {
        return false;
    }

    let Ok(content) = fs::read_to_string(makefile) else {
        return false;
    };
    content.lines().any(|line| line.starts_with("test:"))
}

fn load_validate_toml(raw: &str) -> std::result::Result<Vec<ValidationCommand>, toml::de::Error> {
    let config = toml::from_str::<ValidateConfig>(raw)?;
    Ok(config
        .commands
        .into_iter()
        .filter_map(|mut command| {
            if command.label.trim().is_empty() || command.program.trim().is_empty() {
                return None;
            }
            command.timeout_secs = normalize_timeout(command.timeout_secs);
            Some(command)
        })
        .collect::<Vec<_>>())
}

#[cfg(test)]
mod tests;
