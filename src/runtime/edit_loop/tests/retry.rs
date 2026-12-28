use super::readback::{patch, scripted};
use super::*;

#[tokio::test]
async fn retry_preserves_prefix_and_authority() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("a.rs");
    let original = "fn old() {}\n";
    std::fs::write(&path, original).unwrap();
    let (mut ctx, script) = scripted(
        root,
        vec![patch("denied", "fn changed() {}\n"), vec![], vec![]],
        None,
        false,
    );
    let mut driver = EditLoop::new("denial".into())
        .with_working_dir(root.into())
        .with_max_turns(1);
    let outcome = driver
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    assert_eq!(
        (outcome, script.requests.lock().unwrap().len()),
        (EditLoopOutcome::ApprovalDenied, 1)
    );
    assert_eq!(
        ctx.test_task_status().await,
        crate::runtime::task_state::TaskStatus::Failed
    );
}
