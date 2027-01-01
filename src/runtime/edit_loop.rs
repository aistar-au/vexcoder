mod admission;
mod assertion;
mod native;
mod notice;
mod ordered;
mod proposal;
mod separated;
use admission::Admission;
use admission::Intent;
use anyhow::Result;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

use crate::runtime::ConfiguredSandbox;
use crate::runtime::ModelBackendKind;
use crate::types::ModelProfile;

use super::command::DefaultCommandRunner;
use super::context::{EditReply, RuntimeContext};
use super::task_state::TaskId;
use super::validation::{ValidationResult, ValidationSuite};

#[derive(Debug, thiserror::Error)]
#[error(
    "The last edit was cut off and nothing changed. Send a shorter edit with only the lines that change."
)]
pub(crate) struct CutOffEdit;

#[derive(Hash, PartialEq, Eq)]
enum FailureKey {
    // The task, declared bindings and original bytes stay fixed for this run.
    Missing,
    CutOff,
    Ordered {
        step: usize,
        revision: u128,
    },
    Native {
        binding: usize,
        reason: native::Reason,
        revision: u128,
    },
    Validation {
        label: String,
        exit: i32,
        revision: u128,
    },
}

pub(crate) const UNVERIFIED_NOTICE: &str =
    "Finished without verification. No validation commands ran.";
const DEFAULT_MAX_TURNS: u8 = 6;
const HARD_MAX_TURNS: u8 = 12;

#[derive(Debug, Clone)]
pub struct EditLoop {
    pub task_id: TaskId,
    pub max_turns: u8,
    pub stop_on_clean_validate: bool,
    pub profile: ModelProfile,
    working_dir: PathBuf,
    sandbox: ConfiguredSandbox,
    last_validation_result: Option<ValidationResult>,
    #[cfg(test)]
    native_runs: usize,
    #[cfg(test)]
    processes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EditLimit {
    ToolRounds(u32),
    Attempts(u32),
}

impl EditLimit {
    pub(crate) fn count(self) -> u32 {
        match self {
            Self::ToolRounds(n) | Self::Attempts(n) => n,
        }
    }

    pub(crate) fn notice(self, failure: Option<&str>) -> String {
        let kind = match self {
            Self::ToolRounds(_) => "Tool round",
            Self::Attempts(_) => "Edit attempt",
        };
        let mut text = format!("{kind} limit reached ({}).", self.count());
        if let Some(reason) = failure {
            text.push(' ');
            text.push_str(reason);
        }
        super::validation::bounded_notice(&text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EditLoopOutcome {
    Success {
        patch_applied: bool,
        validate_passed: bool,
    },
    MaxTurnsReached {
        limit: EditLimit,
        last_error: Option<String>,
    },
    RepeatedFailure {
        notice: String,
    },
    FinishedUnverified,
    ApprovalDenied,
    Cancelled,
}

pub(crate) struct FileChecks {
    task: std::sync::Arc<Admission>,
    failure: Option<native::Failure>,
    last_rename: Option<usize>,
    order: Option<ordered::Order>,
    pub(crate) task_recoveries: super::json_handoff::UsedRecoveries,
    suite: ValidationSuite,
    sandbox: ConfiguredSandbox,
    explicit: bool,
    pending: bool,
    checked: Option<(u128, ValidationResult)>,
    /// The last assertion quoted after a failure moved.
    moved: Option<(String, usize)>,
    ready: bool,
    #[cfg(test)]
    runs: usize,
}

impl FileChecks {
    // Only the final state of a settled tool round reaches the next request.
    pub(crate) async fn validation_feedback(
        &mut self,
        root: &Path,
        ledger: &crate::tools::pulse_ledger::PulseLedger,
    ) -> Result<Option<String>> {
        if let Some(order) = self.order.as_mut()
            && order.take_reminder()
        {
            return Ok(self.verification_notice());
        }
        if !std::mem::take(&mut self.pending) {
            return Ok(None);
        }
        // A write can succeed while undoing the entire repair. Report the settled
        // state before another call can rely on the previous revision's check.
        if !ledger.readback(root, self.baseline())? {
            return Ok(Some(
                crate::runtime::policy::RESTORED_WORKSPACE_NOTICE.into(),
            ));
        }
        self.validate(root, ledger).await?;
        Ok(self
            .checked
            .as_ref()
            .map(|(_, result)| self.suite.format_for_retry(result)))
    }

    async fn validate(
        &mut self,
        root: &Path,
        ledger: &crate::tools::pulse_ledger::PulseLedger,
    ) -> Result<()> {
        let revision = ledger.revision();
        if self
            .checked
            .as_ref()
            .is_none_or(|(key, _)| *key != revision)
        {
            let result = self
                .suite
                .run_in_dir_with_sandbox(&DefaultCommandRunner::new(), &self.sandbox, Some(root))
                .await?;
            ledger.readback(root, self.baseline())?;
            self.checked = Some((revision, result));
        }
        Ok(())
    }

    pub(crate) fn instruction(&self) -> &str {
        &self.task.instruction
    }

    pub(crate) fn baseline(&self) -> &std::collections::BTreeMap<String, String> {
        &self.task.original
    }
    pub(crate) fn ready(&self) -> bool {
        self.ready
    }
}

impl EditLoop {
    pub(crate) fn has_policy(input: &str) -> bool {
        input.trim_start().starts_with("[task]")
    }

    pub(crate) fn check_after_write(
        checks: &mut FileChecks,
        ledger: &crate::tools::pulse_ledger::PulseLedger,
        root: &Path,
    ) -> Result<()> {
        let task = &checks.task;
        if task
            .skill
            .as_ref()
            .is_none_or(|skill| skill.checks.is_empty())
        {
            checks.pending = checks.explicit && !checks.suite.commands.is_empty();
            return Ok(());
        }
        let changed = ledger.readback(root, &task.original)?;
        #[cfg(test)]
        {
            checks.runs += 1;
        }
        if let Some(order) = &mut checks.order {
            order.advance_write(task, ledger)?;
        }
        checks.failure = task.native_failure(ledger);
        checks.ready = changed && checks.failure.is_none() && checks.order_complete();
        Ok(())
    }

    pub fn new(task_id: TaskId) -> Self {
        Self {
            task_id,
            max_turns: DEFAULT_MAX_TURNS,
            stop_on_clean_validate: true,
            profile: ModelProfile::default_for_backend(ModelBackendKind::LocalRuntime),
            working_dir: std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir()),
            sandbox: ConfiguredSandbox::default(),
            last_validation_result: None,
            #[cfg(test)]
            native_runs: 0,
            #[cfg(test)]
            processes: 0,
        }
    }

    pub fn with_max_turns(mut self, max_turns: u8) -> Self {
        self.max_turns = clamp_turns(max_turns);
        self
    }

    pub fn last_validation_result(&self) -> Option<&ValidationResult> {
        self.last_validation_result.as_ref()
    }

    pub fn with_profile(mut self, profile: ModelProfile) -> Self {
        self.profile = profile;
        self
    }

    pub fn with_working_dir(mut self, working_dir: PathBuf) -> Self {
        self.working_dir = working_dir;
        self
    }

    pub fn with_sandbox(mut self, sandbox: ConfiguredSandbox) -> Self {
        self.sandbox = sandbox.bind(&self.working_dir);
        self
    }

    pub fn profile_name(&self) -> &str {
        self.profile.name.as_str()
    }

    pub fn set_last_validation_result(&mut self, result: ValidationResult) {
        self.last_validation_result = Some(result);
    }

    pub async fn run(
        &mut self,
        instruction: String,
        ctx: &mut RuntimeContext,
        cancel: &CancellationToken,
    ) -> Result<EditLoopOutcome> {
        if cancel.is_cancelled() {
            return Ok(EditLoopOutcome::Cancelled);
        }
        let task = std::sync::Arc::new(Admission::load(&self.working_dir, &instruction)?);
        ctx.emit_transcript_line(task.description()).await;
        if task
            .skill
            .as_ref()
            .is_some_and(|skill| skill.checks.is_empty())
        {
            ctx.emit_transcript_line("Skill checks not declared.".into())
                .await;
        }
        let read_only = task.intent == Intent::ReadOnly;
        if crate::workspace::find_repo_root(&self.working_dir).is_some() {
            #[cfg(test)]
            {
                self.processes += 1;
            }
            match Self::check_workspace_dirty(&self.working_dir, &[]) {
                Ok(true) => {
                    ctx.emit_transcript_line("Workspace has uncommitted changes.".to_string())
                        .await;
                }
                Ok(false) => {}
                Err(error) => {
                    ctx.emit_transcript_line(format!("Workspace status unavailable. {error}"))
                        .await;
                }
            }
        }
        let root = self.working_dir.clone();
        let (suite, explicit) = if read_only {
            (ValidationSuite::default(), false)
        } else {
            ValidationSuite::for_task(&root)?
        };

        let mut ledger = crate::tools::pulse_ledger::PulseLedger::default();
        ledger.verification_reads = task.readback.is_some();
        self.last_validation_result = None;
        let mut checks = FileChecks {
            task: task.clone(),
            failure: None,
            last_rename: None,
            order: task.readback.map(|_| ordered::Order::default()),
            task_recoveries: Default::default(),
            suite,
            sandbox: self.sandbox.clone(),
            explicit,
            pending: false,
            checked: None,
            moved: None,
            ready: false,
            #[cfg(test)]
            runs: 0,
        };
        let mut attempts = std::collections::HashMap::new();
        let mut message = task.instruction.clone();
        let mut last_error = None;
        self.max_turns = clamp_turns(self.max_turns);
        for pulse in 0..self.max_turns {
            if cancel.is_cancelled() {
                return Ok(EditLoopOutcome::Cancelled);
            }

            tokio::task::yield_now().await;

            if pulse > 0 {
                ledger.begin_retry();
            }
            ctx.emit_transcript_line(format!("Edit attempt {} of {}.", pulse + 1, self.max_turns))
                .await;

            let turn = ctx
                .drive_edit_turn(message, read_only, ledger, checks, cancel)
                .await;

            if cancel.is_cancelled() {
                return Ok(EditLoopOutcome::Cancelled);
            }

            let turn = turn?;
            ledger = turn.ledger;
            checks = turn.checks;
            checks.ready = false;
            if ledger.denied_call.is_some() {
                return Ok(EditLoopOutcome::ApprovalDenied);
            }
            if let Some(limit) = ledger.round_limit {
                return Ok(EditLoopOutcome::MaxTurnsReached {
                    limit: EditLimit::ToolRounds(limit),
                    last_error: checks
                        .ordered_notice()
                        .or_else(|| checks.failure.as_ref().map(|failure| failure.notice(&task)))
                        .map(|text| super::validation::bounded_notice(&text))
                        .or(last_error),
                });
            }
            let patch_applied = ledger.readback(&root, &task.original)?;
            if read_only {
                anyhow::ensure!(!patch_applied, "Unexpected write during read-only task");
                anyhow::ensure!(
                    turn.reply == EditReply::Answered,
                    "Missing diagnostic answer"
                );
                return Ok(EditLoopOutcome::FinishedUnverified);
            }
            #[cfg(test)]
            {
                self.native_runs = checks.runs;
            }
            let (key, notice) = if turn.reply == EditReply::CutOff {
                (FailureKey::CutOff, CutOffEdit.to_string())
            } else if !patch_applied {
                (
                    FailureKey::Missing,
                    "The workspace is unchanged. The task is incomplete.".into(),
                )
            } else if let Some(order) = &checks.order
                && let Some(notice) = checks.ordered_notice()
            {
                (
                    FailureKey::Ordered {
                        step: order.index,
                        revision: ledger.revision(),
                    },
                    notice,
                )
            } else if let Some(failure) = &checks.failure {
                let path = &task.bindings[failure.binding].file;
                let revision = xxhash_rust::xxh3::xxh3_128(
                    ledger.current(path, &task.original[path]).as_bytes(),
                );
                (
                    FailureKey::Native {
                        binding: failure.binding,
                        reason: failure.reason,
                        revision,
                    },
                    failure.notice(&task),
                )
            } else {
                if checks.suite.commands.is_empty() {
                    return Ok(EditLoopOutcome::FinishedUnverified);
                }
                let revision = ledger.revision();
                if checks
                    .checked
                    .as_ref()
                    .is_none_or(|(key, _)| *key != revision)
                {
                    #[cfg(test)]
                    {
                        self.processes += checks.suite.commands.len();
                    }
                    ctx.emit_transcript_line("Running validation.".to_string())
                        .await;
                    tokio::select! {
                        biased;
                        _=cancel.cancelled()=>return Ok(EditLoopOutcome::Cancelled),
                        result=checks.validate(&root, &ledger)=> result?,
                    };
                    if cancel.is_cancelled() {
                        return Ok(EditLoopOutcome::Cancelled);
                    }
                }
                let (_, result) = checks
                    .checked
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Missing validation result"))?;
                self.last_validation_result = Some(result.clone());
                if result.passed {
                    ctx.emit_transcript_line("Validation passed. Exit 0.".into())
                        .await;
                    if self.stop_on_clean_validate {
                        return Ok(EditLoopOutcome::Success {
                            patch_applied,
                            validate_passed: true,
                        });
                    }
                    message = "Validation passed. Exit 0.".into();
                    last_error = None;
                    continue;
                }
                let notice = checks.suite.format_for_retry(result);
                anyhow::ensure!(
                    result.outputs.iter().all(|o| o.stop_reason.is_none()),
                    "{notice}"
                );
                let output = result
                    .retry_failure()
                    .ok_or_else(|| anyhow::anyhow!("Missing failed command"))?;
                (
                    FailureKey::Validation {
                        label: output.label.clone(),
                        exit: output.exit_code,
                        revision,
                    },
                    notice,
                )
            };
            if cancel.is_cancelled() {
                return Ok(EditLoopOutcome::Cancelled);
            }
            let prefix = match &key {
                FailureKey::Missing | FailureKey::CutOff => Some(notice.as_str()),
                FailureKey::Native {
                    reason: native::Reason::Remaining,
                    ..
                } => Some(""),
                _ => None,
            };
            let cut = key == FailureKey::CutOff;
            let count = attempts.entry(key).or_insert(0);
            *count += 1;
            if *count >= 3 {
                return Ok(EditLoopOutcome::RepeatedFailure {
                    notice: if cut {
                        "The edit was cut off 3 times.".into()
                    } else {
                        super::validation::bounded_notice(&format!(
                            "Check failed 3 times. {notice}"
                        ))
                    },
                });
            }
            let reason = super::validation::bounded_notice(&notice);
            message = prefix
                .and_then(|p| checks.retry(&ledger, p))
                .unwrap_or_else(|| reason.clone());
            last_error = Some(reason);
        }
        Ok(EditLoopOutcome::MaxTurnsReached {
            limit: EditLimit::Attempts(self.max_turns.into()),
            last_error,
        })
    }

    pub fn check_workspace_dirty(root: &Path, paths: &[PathBuf]) -> Result<bool> {
        let mut args = vec![
            std::ffi::OsStr::new("status"),
            "--porcelain".as_ref(),
            "-z".as_ref(),
        ];
        if !paths.is_empty() {
            args.push("--".as_ref());
            args.extend(paths.iter().map(|p| p.as_os_str()));
        }
        let output = crate::git::output(root, args)?;
        if !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("not a git repository")
        {
            return Ok(false);
        }
        Ok(!crate::git::checked(output)?.is_empty())
    }
}

fn clamp_turns(pulses: u8) -> u8 {
    pulses.clamp(1, HARD_MAX_TURNS)
}

#[cfg(test)]
pub(crate) mod tests;
