use super::readback::{approved_copy, patch, scripted};
use super::*;

const SOURCE: &str = "fn patched() {\n    let had_end = true;\n    let had_ending = \"had_end\"; // had_end\n    use_it(had_end);\n}\nfn next(had_end: bool) {}\n";
fn renamed() -> String {
    SOURCE
        .replace("let had_end =", "let ended =")
        .replace("use_it(had_end)", "use_it(ended)")
}

async fn check(root: &Path, scope: &str, candidate: &str) -> EditLoopOutcome {
    std::fs::write(root.join("a.rs"), SOURCE).unwrap();
    let (mut ctx, _) = scripted(
        root,
        vec![approved_copy(root, "step", candidate), vec![]],
        None,
        true,
    );
    let mut driver = EditLoop::new("native".into())
        .with_working_dir(root.into())
        .with_max_turns(1);
    let outcome = driver
        .run(
            policy("a.rs", "had_end", "ended", scope),
            &mut ctx,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(driver.native_runs, 1);
    assert_eq!(driver.processes, 0);
    if !matches!(outcome, EditLoopOutcome::FinishedUnverified) {
        assert!(driver.last_validation_result().is_none());
    }
    outcome
}

fn rejected(outcome: EditLoopOutcome, expected: &str) {
    let EditLoopOutcome::MaxTurnsReached {
        last_error: Some(reason),
        ..
    } = outcome
    else {
        panic!("expected {expected}, got {outcome:?}")
    };
    assert!(reason.contains(expected), "{reason}");
}

#[tokio::test]
async fn scoped_rename_after_line_shift() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    let function = "function='patched'";
    let range = "first=2,last=4,before='fn patched() {',after='}'";
    let exact = renamed();
    let leftover = format!(
        "// added\n{}",
        exact.replace("use_it(ended)", "use_it(had_end)")
    );
    rejected(check(root, function, &leftover).await, "a.rs:5");
    rejected(check(root, range, &leftover).await, "a.rs:5");
    rejected(
        check(root, function, &exact.replace("let ended", "let had_end")).await,
        "a.rs:2",
    );
    rejected(
        check(root, function, &exact.replace("next(had_end", "next(ended")).await,
        "a.rs:6",
    );
    rejected(
        check(root, function, &format!("// added\n{exact}")).await,
        "a.rs:1",
    );
    rejected(
        check(root, range, &exact.replace("fn patched()", "fn other()")).await,
        "scope",
    );
    rejected(
        check(root, range, &format!("{exact}fn extra() {{\n}}\n")).await,
        "scope",
    );
    for scope in [function, range] {
        assert!(matches!(
            check(root, scope, &exact).await,
            EditLoopOutcome::FinishedUnverified
        ));
    }
}

#[tokio::test]
async fn combine_bindings_and_limit_coordinates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    let source = "fn patched(){\nuse_it(a);\nuse_it(a);\nuse_it(a);\nuse_it(a);\nuse_it(b);\n}\n";
    let mut task = policy("a.rs", "a", "c", "function='patched'");
    task = task.replace("in a.rs.", "and b to d in a.rs.");
    task.push_str("\n[[task.bindings]]\nfile='a.rs'\nidentifier='b'\nreplacement='d'\nscope={function='patched'}");
    let partial = source.replace("(b)", "(d)");
    for complete in [false, true] {
        std::fs::write(root.join("a.rs"), source).unwrap();
        let candidate = if complete {
            partial.replace("(a)", "(c)")
        } else {
            partial.clone()
        };
        let (mut ctx, _) = scripted(root, vec![patch("multi", &candidate), vec![]], None, true);
        let mut driver = EditLoop::new("multi".into())
            .with_working_dir(root.into())
            .with_max_turns(1);
        let result = driver
            .run(task.clone(), &mut ctx, &CancellationToken::new())
            .await
            .unwrap();
        if complete {
            assert!(matches!(result, EditLoopOutcome::FinishedUnverified))
        } else {
            rejected(result, "a.rs:2, a.rs:3, a.rs:4. Read");
        }
    }
}

#[test]
fn retry_names_only_the_rename_at_the_reported_lines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    let file = "src/tools/operator/patch.rs";
    std::fs::create_dir_all(root.join("src/tools/operator")).unwrap();
    let source = format!(
        "fn patched() {{\n{}use_it(had_end);\nuse_it(other);\n}}\n",
        "\n".repeat(46)
    );
    std::fs::write(root.join(file), source).unwrap();
    let mut input = policy(file, "had_end", "ended", "function='patched'")
        .replace("ended in", "ended and other to changed in");
    input.push_str(&format!("\n[[task.bindings]]\nfile='{file}'\nidentifier='other'\nreplacement='changed'\nscope={{function='patched'}}"));
    let task = Admission::load(root, &input).unwrap();
    let failure = task.native_failure(&Default::default()).unwrap();
    assert_eq!(
        failure.notice(&task),
        "Rename `had_end` to `ended` at src/tools/operator/patch.rs:48. Read the current function before editing."
    );
}
