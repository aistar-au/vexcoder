use super::readback::patch;
use super::*;
use crate::state::StreamBlock;
use std::fs;

#[tokio::test]
async fn approval_mismatch_closes_the_call() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("a.rs");
    fs::write(&file, "original").unwrap();
    let replies = MockApiClient::new(vec![
        patch("approved", "edited"),
        patch("later", "unexpected"),
    ]);
    let manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(replies.clone())),
        crate::tools::ToolOperator::new(root.into()),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    let listener = tokio::spawn(async move {
        let mut results = Vec::new();
        while let Some(update) = rx.recv().await {
            match update {
                UiUpdate::ToolApprovalRequest(request) => {
                    fs::rename(&file, file.with_extension("previous")).unwrap();
                    fs::write(&file, "original").unwrap();
                    request.response_tx.send(true).unwrap();
                }
                UiUpdate::StreamBlockStart {
                    block:
                        StreamBlock::ToolResult {
                            is_error, output, ..
                        },
                    ..
                } => results.push((is_error, output)),
                _ => {}
            }
        }
        results
    });
    let error = EditLoop::new("approval".into())
        .with_working_dir(root.into())
        .run("Edit a.rs".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap_err();
    let status = ctx.test_task_status().await;
    drop(ctx);
    let message = error.to_string();
    assert!(
        message.contains("File changed during approval"),
        "{message}"
    );
    assert_eq!(listener.await.unwrap(), vec![(true, message)]);
    assert_eq!(status, crate::runtime::task_state::TaskStatus::Failed);
    assert_eq!(replies.remaining(), 1);
    assert_eq!(fs::read_to_string(root.join("a.rs")).unwrap(), "original");
}
