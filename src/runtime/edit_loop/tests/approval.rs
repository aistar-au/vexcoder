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

#[cfg(unix)]
#[tokio::test]
async fn file_replaced_after_approval_stops_the_write() {
    use super::readback::call;
    use crate::config::{HookConfig, HookOnFail, HookTrigger};
    use serde_json::json;
    for (tool, args, replaced) in [
        (
            "apply_patch",
            json!({"path":"a.rs","content":"edited"}),
            "a.rs",
        ),
        (
            "rename_file",
            json!({"old_path":"a.rs","new_path":"b.rs"}),
            "a.rs",
        ),
        (
            "rename_file",
            json!({"old_path":"a.rs","new_path":"b.rs"}),
            "b.rs",
        ),
        (
            "write_file",
            json!({"path":"new.rs","content":"edited"}),
            "new.rs",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["a.rs", "b.rs"] {
            fs::write(root.join(name), name).unwrap();
        }
        let replies = MockApiClient::new(vec![
            call("change", tool, args),
            vec![],
            patch("later", "unexpected"),
        ]);
        let manager = ConversationManager::new_with_hooks(
            ApiClient::new_mock(Arc::new(replies.clone())),
            crate::tools::ToolOperator::new(root.into()),
            vec![HookConfig {
                trigger: HookTrigger::PreTool,
                tool: tool.into(),
                command: "sh".into(),
                args: vec!["-c".into(),
                    r#"cd "$1" && if test -e "$2"; then mv "$2" saved && cp -p saved "$2"; else echo external > "$2"; fi"#.into(),
                    "hook".into(), root.to_str().unwrap().into(), replaced.into()],
                on_fail: HookOnFail::Abort,
            }],
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        let listener = tokio::spawn(async move {
            let mut failures = Vec::new();
            while let Some(update) = rx.recv().await {
                match update {
                    UiUpdate::ToolApprovalRequest(req) => req.response_tx.send(true).unwrap(),
                    UiUpdate::StreamBlockStart {
                        block:
                            StreamBlock::ToolResult {
                                output,
                                is_error: true,
                                ..
                            },
                        ..
                    } => failures.push(output),
                    _ => {}
                }
            }
            failures
        });
        let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
        let result = EditLoop::new("hook".into())
            .with_working_dir(root.into())
            .with_max_turns(1)
            .run("Edit files".into(), &mut ctx, &CancellationToken::new())
            .await;
        for name in ["a.rs", "b.rs"] {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), name, "{tool}");
        }
        if replaced == "new.rs" {
            assert_eq!(
                fs::read_to_string(root.join(replaced)).unwrap(),
                "external\n"
            );
        } else {
            assert_eq!(fs::read_to_string(root.join("saved")).unwrap(), replaced);
        }
        let message = result.unwrap_err().to_string();
        assert!(message.contains("File changed after approval"), "{message}");
        assert_eq!(
            ctx.test_task_status().await,
            crate::runtime::task_state::TaskStatus::Failed
        );
        drop(ctx);
        assert_eq!(listener.await.unwrap(), vec![message]);
        assert_eq!(replies.remaining(), 2);
    }
}

#[test]
fn approved_replacements_release_the_file_between_checks() {
    use crate::tools::{ToolOperator, pulse_ledger::PulseLedger};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("a.rs");
    fs::write(&path, "original").unwrap();
    let mut op = ToolOperator::new(root.into());
    let mut ledger = PulseLedger::default();

    for content in ["first", "second"] {
        let proposal = Arc::new(
            PulseLedger::proposal(
                &op,
                "apply_patch",
                &serde_json::json!({"path": "a.rs", "content": content}),
            )
            .unwrap(),
        );
        ledger.check_before_dispatch(&op, &proposal).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            fs::File::options()
                .read(true)
                .share_mode(0)
                .open(&path)
                .expect("approval and earlier receipts must release the file");
        }
        op.approved_writes = Some(proposal.clone());
        let pending = op
            .propose_patch("a.rs", &op.read_file("a.rs").unwrap(), content)
            .unwrap();
        op.apply_patch(pending).unwrap();
        op.approved_writes = None;
        ledger
            .record(&op, content, Arc::try_unwrap(proposal).unwrap())
            .unwrap();
        assert!(ledger.readback(root, &Default::default()).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
    }
}
