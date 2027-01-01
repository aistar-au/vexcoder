use super::*;

// Recorded on b48f13c8, task-edit/1/tx_10_0001 restored the starting text.
// The next edit tried to restore it again.
#[tokio::test]
async fn restored_workspace_supersedes_the_previous_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    validation(root);
    let original = "fn original() {}\n";
    std::fs::write(root.join("a.rs"), original).unwrap();
    let (mut ctx, script) = scripted(
        root,
        vec![
            patch("first", "fn changed() {}\n"),
            patch("restore", original),
            vec![],
        ],
        None,
        true,
    );
    let mut driver = EditLoop::new("repair".into())
        .with_working_dir(root.into())
        .with_max_turns(1);
    let outcome = driver
        .run("Repair a.rs".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    let requests = script.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        matches!(&requests[1].last().unwrap().content, crate::types::Content::Text(s) if s.contains("Validation passed"))
    );
    assert!(
        matches!(&requests[2].last().unwrap().content, crate::types::Content::Text(s) if s.contains("restored the starting") && s.contains("No changes remain"))
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        original
    );
    assert_eq!(
        std::fs::read_to_string(root.join("checks"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert!(matches!(outcome, EditLoopOutcome::MaxTurnsReached { .. }));
}

#[tokio::test]
async fn restored_workspace_requires_every_file_to_match() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    validation(root);
    for path in ["a.rs", "b.rs"] {
        std::fs::write(root.join(path), "fn original() {}\n").unwrap();
    }
    let other = call(
        "second",
        "apply_patch",
        json!({"path":"b.rs","content":"fn changed() {}\n"}),
    );
    let (mut ctx, script) = scripted(
        root,
        vec![
            patch("first", "fn changed() {}\n"),
            other,
            patch("undo", "fn original() {}\n"),
            vec![],
        ],
        None,
        true,
    );
    let outcome = EditLoop::new("repair".into())
        .with_working_dir(root.into())
        .with_max_turns(1)
        .run(
            "Repair both files".into(),
            &mut ctx,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(outcome, EditLoopOutcome::Success { .. }));
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn original() {}\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("b.rs")).unwrap(),
        "fn changed() {}\n"
    );
    let requests = script.requests.lock().unwrap();
    assert!(
        matches!(&requests[3].last().unwrap().content, crate::types::Content::Text(s) if s.contains("Validation passed"))
    );
}
