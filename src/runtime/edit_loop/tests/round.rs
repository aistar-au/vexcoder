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
