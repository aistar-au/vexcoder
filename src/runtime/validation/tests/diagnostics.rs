use super::super::{
    ValidationCommand, ValidationOutput, ValidationResult, ValidationSuite, command_output,
};
use crate::runtime::CommandResult;

fn output(label: &str, exit_code: i32, stderr: &str, stdout: &str) -> ValidationOutput {
    command_output(
        &ValidationCommand {
            label: label.into(),
            program: "check".into(),
            args: Vec::new(),
            timeout_secs: 1,
        },
        CommandResult {
            exit_code,
            stderr: stderr.into(),
            stdout: stdout.into(),
        },
    )
}

#[test]
fn retry_prefers_the_first_actionable_diagnostic() {
    let warning = "   Checking sample v0.1.0\nwarning: unused variable\n  --> a.rs:1\n   |\n 1 | let a = 2;\n   |     ^\n   = note: unused variables\n\nwarning: sample generated 1 warning\n";
    let error = "error[E0425]: missing name";
    let compiler = output(
        "compile",
        101,
        &format!("{warning}{error}\nerror: later\n"),
        "",
    );
    let failed_test = output(
        "tests",
        2,
        &format!(
            "{warning}    Finished test profile\n     Running tests/main.rs\nerror: test failed, to rerun pass --test main"
        ),
        "running 1 test\ntest first ... FAILED\nthread 'first' panicked at a.rs:4",
    );
    let notice = |outputs| {
        ValidationSuite::default().format_for_retry(&ValidationResult {
            passed: false,
            outputs,
        })
    };
    let silent = output("silent", 1, "", "");
    let success = output("success", 0, "", "success output");
    let notices = [
        notice(vec![compiler.clone(), failed_test.clone()]),
        notice(vec![silent.clone(), success, compiler]),
        notice(vec![output("lint", 1, warning, ""), failed_test]),
        notice(vec![silent]),
    ];
    assert_eq!(
        notices,
        [
            "Exit 101. 2 checks failed. compile. error[E0425]: missing name",
            "Exit 101. 2 checks failed. compile. error[E0425]: missing name",
            "Exit 2. 2 checks failed. tests. thread 'first' panicked at a.rs:4",
            "Exit 1. 1 check failed. silent.",
        ]
    );
}
