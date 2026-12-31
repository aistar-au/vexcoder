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

#[test]
fn warning_suggestions_leave_the_first_failure_visible() {
    let warning = "warning: unused import\n  --> a.rs:99:1\nhelp: remove this import\n99 - use old;\n99 + use new;\n";
    let error = "error[E0425]: missing name";
    let failed = "thread 'case' panicked at a.rs:3";
    let first = |stderr: &str, stdout: &str| output("check", 1, stderr, stdout).first_diagnostic;
    assert_eq!(
        first(&format!("{warning}{error}"), "").as_deref(),
        Some(error)
    );
    assert_eq!(first(warning, failed).as_deref(), Some(failed));
    assert_eq!(
        first("99 - missing records", "").as_deref(),
        Some("99 - missing records")
    );
    assert_eq!(
        first("warning: unused\n+ unexpected", "").as_deref(),
        Some("+ unexpected")
    );
}

// The panic text comes from saved failures of these four tests.
#[test]
fn retry_reports_the_panic_message_after_its_location() {
    let carriage = format!(
        "\"{}needle\\r [bytes 8000-9007 of a long line]\"",
        "x".repeat(993)
    );
    let boundary = format!(
        "byte index 100 is not a char boundary; it is inside 'é' (bytes 99..101) of `{}{}`[...]",
        "z".repeat(99),
        "é".repeat(78)
    );
    let pair = format!(
        "assertion `left == right` failed\n  left: \"{0}a\"\n right: \"{0}b\"",
        "尾".repeat(4000)
    );
    for (header, message, wanted) in [
        (
            "thread 'tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return' (1668436) panicked at src/tools/scan_tests.rs:128:5:",
            carriage.as_str(),
            vec!["\"xxx", "needle\\r [bytes 8000-9007 of a long line]\""],
        ),
        (
            "thread 'tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so' (37549795) panicked at src/tools/pages.rs:110:28:",
            &boundary,
            vec!["byte index 100 is not a char boundary; it is inside 'é' (bytes 99..101)"],
        ),
        (
            "thread 'tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor' (1521504) panicked at src/tools/pages_tests.rs:127:5:",
            "assertion `left == right` failed\n  left: Line(6)\n right: Line(4)",
            vec!["assertion `left == right` failed left: Line(6) right: Line(4)"],
        ),
        (
            "thread 'state::conversation::tools::arguments::tests::schema_domain_regression' (37557882) panicked at src/state/conversation/tools/arguments_tests.rs:139:5:",
            "(x: lines 2-3 of 3, 11 bytes from 6, version 7abb0791, end of the file)\nbeta\ngamma",
            vec![
                "(x: lines 2-3 of 3, 11 bytes from 6, version 7abb0791, end of the file) beta gamma",
            ],
        ),
        (
            "thread 'a' (1) panicked at a.rs:1:1:",
            &pair,
            vec!["left: \"尾", "尾a\" right: \"尾", "尾b\""],
        ),
        ("thread 'a' (1) panicked at a.rs:1:1:", "", vec![]),
    ] {
        let stdout = format!(
            "running 1 test\ntest case ... FAILED\n\nfailures:\n\n---- case stdout ----\n\n{header}\n{message}\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\n\nfailures:\n    case\n\ntest result: FAILED. 0 passed; 1 failed\n"
        );
        let rerun = "error: test failed, to rerun pass `--lib`";
        for exit_code in [101, i32::MAX] {
            let failed = output("focused test", exit_code, rerun, &stdout);
            let notice = ValidationSuite::default().format_for_retry(&ValidationResult {
                passed: false,
                outputs: vec![failed],
            });
            assert!(
                notice.starts_with(&format!(
                    "Exit {exit_code}. 1 check failed. focused test. {header}"
                )),
                "{notice}"
            );
            for part in &wanted {
                assert!(notice.contains(part), "{part} is missing from {notice}");
            }
            assert!(
                notice.ends_with(wanted.last().unwrap_or(&header)) || message == boundary,
                "{notice}"
            );
            assert!(notice.chars().count() <= 300, "{notice}");
        }
    }
}
