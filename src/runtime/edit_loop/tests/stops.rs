use super::readback::{call, patch, scripted};
use super::*;
use serde_json::json;

#[tokio::test]
async fn edit_round_limit_stops_before_validation_or_retry() {
    let lock = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&lock, "VEX_MAX_TOOL_ROUNDS");
    lock.set_var("VEX_MAX_TOOL_ROUNDS", "2");
    for write in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        round::validation(root);
        std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
        let read = |id, offset| call(id, "read_file", json!({"path":"a.rs","offset":offset}));
        let (mut ctx, script) = scripted(
            root,
            vec![
                if write {
                    patch("change", "fn b() {}\n")
                } else {
                    read("first", 1)
                },
                read("second", 2),
                read("third", 3),
                vec![],
            ],
            None,
            true,
        );
        let mut driver = EditLoop::new("limit".into()).with_working_dir(root.into());
        let outcome = driver
            .run(
                "Rename a to b in a.rs.".into(),
                &mut ctx,
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(
            matches!(
                outcome,
                EditLoopOutcome::MaxTurnsReached {
                    limit: 2,
                    last_error: Some(_)
                }
            ),
            "{outcome:?}"
        );
        assert_eq!(script.requests.lock().unwrap().len(), 3);
        assert!(driver.last_validation_result().is_none());
        assert!(!root.join("checks").exists());
    }
}
