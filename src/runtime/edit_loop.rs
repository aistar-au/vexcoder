mod admission;
mod native;
use admission::{Admission, Intent};
use anyhow::Result;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

use crate::runtime::ConfiguredSandbox;
use crate::runtime::ModelBackendKind;
use crate::types::ModelProfile;

use super::command::DefaultCommandRunner;
use super::context::RuntimeContext;
use super::task_state::TaskId;
use super::validation::{ValidationResult, ValidationSuite};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditLoopOutcome {
    Success {
        patch_applied: bool,
        validate_passed: bool,
    },
    MaxTurnsReached {
        last_error: Option<String>,
    },
    ApprovalDenied,
    Cancelled,
}

impl EditLoop {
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
        self.sandbox = sandbox;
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
        let task = Admission::load(&self.working_dir, &instruction)?;
        ctx.emit_transcript_line(task.description());
        let read_only = task.intent == Intent::ReadOnly;
        if crate::workspace::find_repo_root(&self.working_dir).is_some() {
            #[cfg(test)]
            {
                self.processes += 1;
            }
            match Self::check_workspace_dirty(&self.working_dir, &[]) {
                Ok(true) => {
                    ctx.emit_transcript_line(
                    "[edit loop warning: workspace has uncommitted changes; proceeding without mutating git state]"
                        .to_string(),
                );
                }
                Ok(false) => {}
                Err(error) => {
                    ctx.emit_transcript_line(format!(
                        "[edit loop warning: skipped workspace-dirty check: {error}]"
                    ));
                }
            }
        }
        let root = self.working_dir.clone();
        let validation_suite = ValidationSuite::for_task(&root)?;
        let runner = DefaultCommandRunner::new();

        let mut ledger = crate::tools::pulse_ledger::PulseLedger::default();
        self.last_validation_result = None;
        let mut retry_context = String::new();
        for pulse in 0..self.max_turns {
            if cancel.is_cancelled() {
                return Ok(EditLoopOutcome::Cancelled);
            }

            tokio::task::yield_now().await;

            let message = if retry_context.is_empty() {
                instruction.clone()
            } else {
                format!("{instruction}\n\n{retry_context}")
            };

            ctx.emit_transcript_line(format!(
                "[edit loop pulse {}/{}]",
                pulse + 1,
                self.max_turns
            ));

            let turn = ctx
                .drive_edit_turn(message, read_only, ledger, cancel)
                .await;

            if cancel.is_cancelled() {
                return Ok(EditLoopOutcome::Cancelled);
            }

            let turn = turn?;
            ledger = turn.ledger;
            if ledger.denied_call.is_some() {
                return Ok(EditLoopOutcome::ApprovalDenied);
            }
            let patch_applied = ledger.readback(&root, &task.original)?;
            if read_only {
                anyhow::ensure!(!patch_applied, "Unexpected write during read-only task");
                anyhow::ensure!(turn.answered, "Missing diagnostic answer");
                return Ok(EditLoopOutcome::Success {
                    patch_applied: false,
                    validate_passed: false,
                });
            }
            if !patch_applied {
                ctx.emit_transcript_line("[edit loop: no patch applied, retrying]".to_string());
                retry_context =
                    "[previous pulse produced no patch; propose and apply a concrete edit]"
                        .to_string();
                continue;
            }

            #[cfg(test)]
            {
                self.native_runs += 1;
            }
            if let Some(failure) = task.native_failure(&ledger) {
                retry_context = failure.notice(&task);
                continue;
            }
            #[cfg(test)]
            {
                self.processes += validation_suite.commands.len();
            }
            ctx.emit_transcript_line("[edit loop: running validation]".to_string());
            let validation_result = validation_suite
                .run_in_dir_with_sandbox(&runner, &self.sandbox, Some(&root))
                .await?;
            if cancel.is_cancelled() {
                return Ok(EditLoopOutcome::Cancelled);
            }
            ledger.readback(&root, &task.original)?;
            self.set_last_validation_result(validation_result.clone());

            if validation_result.passed {
                ctx.emit_transcript_line("[edit loop: validation passed]".to_string());
                if self.stop_on_clean_validate {
                    return Ok(EditLoopOutcome::Success {
                        patch_applied,
                        validate_passed: true,
                    });
                }
            } else {
                retry_context = validation_suite.format_for_retry(&validation_result);
                ctx.emit_transcript_line("[edit loop: validation failed, retrying]".to_string());
            }
        }

        Ok(EditLoopOutcome::MaxTurnsReached {
            last_error: self
                .last_validation_error()
                .or_else(|| (!retry_context.is_empty()).then_some(retry_context)),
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

    fn last_validation_error(&self) -> Option<String> {
        self.last_validation_result.as_ref().and_then(|result| {
            if result.passed {
                return None;
            }

            result
                .outputs
                .iter()
                .find(|output| output.exit_code != 0)
                .map(|output| format!("{} exited with {}", output.label, output.exit_code))
                .or_else(|| Some("validation failed".to_string()))
        })
    }
}

fn clamp_turns(pulses: u8) -> u8 {
    pulses.clamp(1, HARD_MAX_TURNS)
}

#[cfg(test)]
mod tests;
