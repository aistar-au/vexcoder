use super::readback::{call, patch, scripted};
use super::*;
use serde_json::json;

#[tokio::test]
async fn mismatched_edit_returns_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
    let miss = call(
        "miss",
        "edit_file",
        json!({"path":"a.rs","old_str":"absent","new_str":"b"}),
    );
    let (mut ctx, script) = scripted(
        root,
        vec![
            miss,
            call(
                "missing",
                "edit_file",
                json!({"path":"missing.rs","old_str":"a","new_str":"b"}),
            ),
            patch("fixed", "fn b() {}\n"),
            vec![],
        ],
        None,
        true,
    );
    let outcome = EditLoop::new("repair".into())
        .with_working_dir(root.into())
        .with_max_turns(1)
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::Success { .. }));
    let requests = script.requests.lock().unwrap();
    let result = serde_json::to_value(requests[1].last().unwrap()).unwrap();
    assert_eq!(result["content"][0]["tool_use_id"], "miss");
    assert_eq!(result["content"][0]["is_error"], true);
    assert!(result.to_string().contains("not found"), "{result}");
    let missing = serde_json::to_value(requests[2].last().unwrap()).unwrap();
    assert_eq!(missing["content"][0]["tool_use_id"], "missing");
    assert_eq!(missing["content"][0]["is_error"], true);
    assert!(!root.join("missing.rs").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn b() {}\n"
    );
}

#[cfg(unix)]
fn validation(root: &Path) {
    std::fs::create_dir_all(root.join(".vex")).unwrap();
    std::fs::write(
        root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='check'\nprogram='sh'\nargs=['-c','echo checked >> checks']\n",
    )
    .unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn approved_command_refreshes_edited_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    validation(root);
    for external in [true, false] {
        let path = root.join("a.rs");
        std::fs::write(&path, "fn f(){let a=0;}\n").unwrap();
        let format = call(
            "format",
            "run_command",
            json!({"command":"sh","args":["-c","echo 'fn f(){let b=0;}' > a.rs"]}),
        );
        let (mut ctx, _) = scripted(
            root,
            vec![patch("edit", "fn f(){let b = 0;}\n"), format, vec![]],
            external.then_some("fn unexpected() {}\n"),
            true,
        );
        let mut driver = EditLoop::new("format".into())
            .with_working_dir(root.into())
            .with_max_turns(1);
        let result = driver
            .run(
                policy("a.rs", "a", "b", "function='f'"),
                &mut ctx,
                &CancellationToken::new(),
            )
            .await;
        if external {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("Readback mismatch")
            );
            assert!(!root.join("checks").exists());
            assert_eq!(
                std::fs::read_to_string(path).unwrap(),
                "fn unexpected() {}\n"
            );
        } else {
            assert!(
                matches!(result, Ok(EditLoopOutcome::Success { .. })),
                "{result:?}"
            );
            assert_eq!(std::fs::read_to_string(path).unwrap(), "fn f(){let b=0;}\n");
            assert_eq!(
                std::fs::read_to_string(root.join("checks")).unwrap(),
                "checked\n"
            );
        }
    }
}
