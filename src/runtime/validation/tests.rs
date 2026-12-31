use super::{
    ValidationOutput, ValidationResult, ValidationSuite, load_validate_toml,
    makefile_has_test_target,
};
use std::fs;

#[tokio::test]
async fn validation_suite_formats_failure_output_for_retry() {
    let suite = ValidationSuite { commands: vec![] };
    let result = ValidationResult {
        passed: false,
        outputs: vec![ValidationOutput {
            label: "cargo test".to_string(),
            exit_code: 101,
            stop_reason: None,
            first_diagnostic: None,
            stdout_tail: String::new(),
            stderr_tail: "assertion failed".to_string(),
            stdout_tail_limited: false,
            stderr_tail_limited: false,
        }],
    };
    let formatted = suite.format_for_retry(&result);
    assert!(formatted.contains("cargo test") && formatted.contains("assertion failed"));
}

#[test]
fn validation_suite_infers_rust_and_node_when_both_present() {
    let workspace = tempfile::tempdir().unwrap();
    fs::write(
        workspace.path().join("Cargo.toml"),
        "[package]\nname=\"x\"\n",
    )
    .unwrap();
    fs::write(workspace.path().join("package.json"), "{\"name\":\"x\"}").unwrap();
    let suite = ValidationSuite::infer_from_repo(workspace.path());
    let labels: Vec<_> = suite
        .commands
        .iter()
        .map(|c| c.label.to_ascii_lowercase())
        .collect();
    assert!(labels.iter().any(|l| l.contains("cargo")));
    assert!(labels.iter().any(|l| l.contains("npm")));
}

#[test]
fn load_validate_toml_parses_valid_and_rejects_invalid() {
    let valid = "[[commands]]\nlabel = 'cargo test'\nprogram = 'cargo'\nargs = [\"test\"]\n";
    let cmds = load_validate_toml(valid).expect("valid toml");
    assert_eq!(cmds[0].program, "cargo");

    let invalid = "[[commands]]\nlabel = 'x'\nprogram = 'cargo'\nargs = [\"test\"\n";
    assert!(load_validate_toml(invalid).is_err());
}

#[test]
fn makefile_test_target_detection_requires_column_zero() {
    let workspace = tempfile::tempdir().unwrap();
    fs::write(
        workspace.path().join("Makefile"),
        "all:\n\t@echo test: indented\n",
    )
    .unwrap();
    assert!(!makefile_has_test_target(workspace.path()));

    fs::write(workspace.path().join("Makefile"), "test:\n\tcargo test\n").unwrap();
    assert!(makefile_has_test_target(workspace.path()));
}

// The historical name describes the false success that this regression guards against.
#[tokio::test]
async fn empty_validation_suite_reports_passed_with_no_outputs() {
    use crate::runtime::command::DefaultCommandRunner;
    let suite = ValidationSuite::default();
    let result = suite.run(&DefaultCommandRunner::new()).await.unwrap();
    assert!(result.outputs.is_empty());
    assert!(!result.passed, "an empty suite cannot establish success");
}

#[tokio::test]
async fn empty_suite_is_not_run() {
    use crate::runtime::{ConfiguredSandbox, command::DefaultCommandRunner};
    let root = tempfile::tempdir().unwrap();
    let runner = DefaultCommandRunner::new();
    let (suite, explicit) = ValidationSuite::for_task(root.path()).unwrap();
    assert!(!explicit);
    let plain = suite.run_in_dir(&runner, Some(root.path())).await.unwrap();
    let sandboxed = suite
        .run_in_dir_with_sandbox(&runner, &ConfiguredSandbox::default(), Some(root.path()))
        .await
        .unwrap();
    assert_eq!((plain.passed, sandboxed.passed), (false, false));
    assert!(plain.outputs.is_empty() && sandboxed.outputs.is_empty());
}

#[test]
fn retry_keeps_leading_diagnostic_in_command_order() {
    let command = super::ValidationCommand {
        program: "check".into(),
        args: Vec::new(),
        label: "test".into(),
        timeout_secs: 1,
    };
    let output = super::command_output(
        &command,
        crate::runtime::CommandResult {
            exit_code: 2,
            stdout: String::new(),
            stderr: format!("a.rs:3 missing field\n{}", "尾".repeat(9000)),
        },
    );
    assert!(output.stderr_tail_limited && !output.stderr_tail.contains("missing field"));
    let mut second = output.clone();
    second.first_diagnostic = Some("later".into());
    let notice = ValidationSuite::default().format_for_retry(&ValidationResult {
        passed: false,
        outputs: vec![output, second],
    });
    assert_eq!(
        notice,
        "Exit 2. 2 checks failed. test. a.rs:3 missing field"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn validation_requires_every_output_and_stops_on_timeout() {
    use crate::runtime::{ConfiguredSandbox, command::DefaultCommandRunner};
    let runner = DefaultCommandRunner::new();
    let mut suite = ValidationSuite {
        commands: load_validate_toml(
            "[[commands]]\nlabel='one'\nprogram='true'\n[[commands]]\nlabel='two'\nprogram='true'",
        )
        .unwrap(),
    };
    let all = suite.run(&runner).await.unwrap();
    assert!(all.passed);
    assert!(!suite.collect_outputs(all.outputs[..1].to_vec()).passed);
    assert!(
        !suite
            .collect_outputs(vec![all.outputs[0].clone(); 2])
            .passed
    );
    suite.commands[1].program = "false".into();
    let mixed = suite.run(&runner).await.unwrap();
    assert!(!mixed.passed);
    assert_eq!(mixed.outputs[0].exit_code, 0);
    assert_ne!(mixed.outputs[1].exit_code, 0);
    suite.commands[1].program = "sleep".into();
    suite.commands[1].args = vec!["2".into()];
    suite.commands[1].timeout_secs = 1;
    let timed = suite
        .run_in_dir_with_sandbox(&runner, &ConfiguredSandbox::default(), None)
        .await
        .unwrap();
    assert!(!timed.passed);
    assert_eq!(
        timed.outputs[1].stop_reason,
        Some(super::ValidationStop::Timeout { seconds: 1 })
    );
    assert_eq!(mixed.outputs[1].stop_reason, None);
    suite.commands[1].program = "missing-command-for-validation-test".into();
    let unavailable = suite.run(&runner).await.unwrap();
    assert_eq!(
        unavailable.outputs[1].stop_reason,
        Some(super::ValidationStop::Runner)
    );
    assert!(timed.outputs[1].exit_code < 0 && timed.outputs[1].stderr_tail.contains("timed out"));
}

use crate::runtime::command::{
    CommandHandle, CommandRequest, CommandResult, CommandRunner, OutputChunk, PtySession,
};

#[derive(Default)]
struct ScriptedRunner {
    events: std::sync::Mutex<Vec<String>>,
}

impl CommandRunner for ScriptedRunner {
    async fn run_one_shot(&self, req: CommandRequest) -> anyhow::Result<CommandResult> {
        let record = |event| {
            self.events
                .lock()
                .unwrap()
                .push(format!("{event} {}", req.program))
        };
        record("start");
        tokio::task::yield_now().await;
        record("end");
        Ok(CommandResult {
            exit_code: 0,
            stdout: String::new(),
            stderr: String::new(),
        })
    }

    async fn run_streaming(
        &self,
        _: CommandRequest,
        _: tokio::sync::mpsc::Sender<OutputChunk>,
    ) -> anyhow::Result<CommandHandle> {
        unreachable!()
    }

    async fn cancel(&self, _: CommandHandle) -> anyhow::Result<()> {
        unreachable!()
    }

    fn attach_pty(&self, _: CommandRequest) -> anyhow::Result<PtySession> {
        unreachable!()
    }
}

#[tokio::test]
async fn validation_commands_run_one_at_a_time_in_declared_order() {
    let suite = ValidationSuite {
        commands: load_validate_toml(
            "[[commands]]\nlabel='one'\nprogram='one'\n[[commands]]\nlabel='two'\nprogram='two'",
        )
        .unwrap(),
    };
    let runner = ScriptedRunner::default();
    assert!(suite.run(&runner).await.unwrap().passed);
    let sandbox = crate::runtime::ConfiguredSandbox::default();
    assert!(
        suite
            .run_in_dir_with_sandbox(&runner, &sandbox, None)
            .await
            .unwrap()
            .passed
    );
    let order = ["start one", "end one", "start two", "end two"];
    assert_eq!(runner.events.into_inner().unwrap(), order.repeat(2));
}

#[test]
fn retry_uses_the_first_diagnostic_before_output_is_shortened() {
    let command = super::ValidationCommand {
        program: "check".into(),
        args: vec![],
        label: "project".into(),
        timeout_secs: 1,
    };
    let progress =
        "   Compiling sample v0.1.0\n    Finished test profile\n     Running tests/main.rs\n";
    for (stderr, stdout, expected) in [
        (
            format!(
                "{progress}error[E0425]: missing value\nerror: later\n{}",
                "尾".repeat(9000)
            ),
            String::new(),
            "error[E0425]: missing value",
        ),
        (
            format!("{progress}error: test failed, to rerun pass --test main\n"),
            format!(
                "running 2 tests\ntest first ... ok\ntest other ... FAILED\n\nfailures:\n\n---- other stdout ----\nthread 'other' panicked at a.rs:4\n{}",
                "尾".repeat(9000)
            ),
            "thread 'other' panicked at a.rs:4",
        ),
        (
            "\n".into(),
            "  custom check found a mismatch\nsecond line".into(),
            "custom check found a mismatch",
        ),
        (
            "test only ... FAILED\n".into(),
            String::new(),
            "test only ... FAILED",
        ),
    ] {
        let output = super::command_output(
            &command,
            CommandResult {
                exit_code: 1,
                stdout,
                stderr,
            },
        );
        assert_eq!(output.first_diagnostic.as_deref(), Some(expected));
        let result = ValidationResult {
            passed: false,
            outputs: vec![output],
        };
        let notice = ValidationSuite::default().format_for_retry(&result);
        assert!(notice.ends_with(expected), "{notice}");
        assert!(notice.chars().count() <= 300);
    }
}

mod diagnostics;

#[cfg(unix)]
mod cleanup;
