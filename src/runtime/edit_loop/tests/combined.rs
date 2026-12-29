use super::readback::{call, scripted};
use super::*;
use serde_json::json;

#[tokio::test]
async fn combined_edits_verify_the_prepared_bytes() {
    for (name, input) in [
        (
            "edit_file",
            json!({"path":"a.rs","old_str":"let a=0;use_it(a);","new_str":"let b=0;use_it(b);"}),
        ),
        (
            "apply_patch",
            json!({"path":"a.rs","patch":"@@\n-fn f(){let a=0;use_it(a);}\n+fn f(){let b=0;use_it(b);}\n"}),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        let (mut ctx, script) = scripted(
            root,
            vec![
                call("source", "read_file", json!({"path":"a.rs"})),
                call("exact", name, input),
                vec![],
            ],
            None,
            true,
        );
        let result = EditLoop::new("combined".into())
            .with_working_dir(root.into())
            .with_max_turns(1)
            .run(task, &mut ctx, &CancellationToken::new())
            .await;
        assert!(
            matches!(
                result,
                Ok(EditLoopOutcome::Success {
                    validate_passed: true,
                    ..
                })
            ),
            "{name} {result:?}"
        );
        assert_eq!(script.requests.lock().unwrap().len(), 2);
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(b);}\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            "checked\n"
        );
    }
}
