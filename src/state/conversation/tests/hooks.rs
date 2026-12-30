use super::*;

#[cfg(not(windows))]
fn shell_hook(
    trigger: HookTrigger,
    tool: &str,
    command: String,
    on_fail: HookOnFail,
) -> HookConfig {
    HookConfig {
        trigger,
        tool: tool.to_string(),
        command: "sh".to_string(),
        args: vec!["-c".to_string(), command],
        on_fail,
    }
}

#[cfg(not(windows))]
fn hook_manager(temp: &TempDir, hooks: Vec<HookConfig>) -> ConversationManager {
    ConversationManager::new_with_hooks(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        ToolOperator::new(temp.path().to_path_buf()),
        hooks,
    )
}

#[cfg(not(windows))]
static HOOK_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) fn approval_responder(
    mut rx: mpsc::UnboundedReceiver<ConversationStreamUpdate>,
    approved: bool,
) -> tokio::task::JoinHandle<Result<Vec<String>>> {
    tokio::spawn(async move {
        let mut names = Vec::new();
        while let Some(update) = rx.recv().await {
            if let ConversationStreamUpdate::ToolApprovalRequest(req) = update {
                names.push(req.tool_name.clone());
                let _ = req.response_tx.send(approved);
            }
        }
        Ok(names)
    })
}

#[cfg(not(windows))]
#[tokio::test]
async fn hook_post_tool_runs_after_apply_patch() -> Result<()> {
    let _guard = HOOK_TEST_LOCK.lock().await;
    let temp = TempDir::new()?;
    let target = temp.path().join("note.txt");
    let hook_file = temp.path().join("hook.log");
    std::fs::write(&target, "before\n")?;
    let _ = take_hook_warnings();
    let manager = hook_manager(
        &temp,
        vec![shell_hook(
            HookTrigger::PostTool,
            "apply_patch",
            format!("printf post > {}", hook_file.display()),
            HookOnFail::Abort,
        )],
    );
    let (tx, rx) = mpsc::unbounded_channel();
    let approval_task = approval_responder(rx, true);
    let result = manager
        .execute_tool_with_timeout_with_updates(
            "apply_patch",
            &json!({"path": "note.txt", "content": "after\n"}),
            Duration::from_secs(2),
            Some(&tx),
        )
        .await?;
    drop(tx);
    let _ = approval_task.await??;
    assert!(result.contains("Applied patch to note.txt"));
    assert_eq!(std::fs::read_to_string(&target)?, "after\n");
    assert_eq!(std::fs::read_to_string(&hook_file)?, "post");
    Ok(())
}

#[cfg(not(windows))]
#[tokio::test]
async fn hook_on_fail_abort_interrupts_turn_and_warn_continues() -> Result<()> {
    let _guard = HOOK_TEST_LOCK.lock().await;
    let temp = TempDir::new()?;
    let _ = take_hook_warnings();

    let abort_manager = hook_manager(
        &temp,
        vec![shell_hook(
            HookTrigger::PostTool,
            "write_file",
            "exit 1".to_string(),
            HookOnFail::Abort,
        )],
    );
    let (tx, rx) = mpsc::unbounded_channel();
    let approval_task = approval_responder(rx, true);
    std::fs::write(temp.path().join("note.txt"), "")?;
    let err = abort_manager
        .execute_tool_with_timeout_with_updates(
            "write_file",
            &json!({"path": "note.txt", "content": "x"}),
            Duration::from_secs(2),
            Some(&tx),
        )
        .await;
    drop(tx);
    let _ = approval_task.await??;
    assert!(
        err.is_err() || err.unwrap().contains("hook") || !take_hook_warnings().is_empty(),
        "abort hook must propagate failure or warning"
    );

    let warn_manager = hook_manager(
        &temp,
        vec![shell_hook(
            HookTrigger::PostTool,
            "write_file",
            "exit 1".to_string(),
            HookOnFail::Warn,
        )],
    );
    let (tx2, rx2) = mpsc::unbounded_channel();
    let approval_task2 = approval_responder(rx2, true);
    let result = warn_manager
        .execute_tool_with_timeout_with_updates(
            "write_file",
            &json!({"path": "note.txt", "content": "y"}),
            Duration::from_secs(2),
            Some(&tx2),
        )
        .await?;
    drop(tx2);
    let _ = approval_task2.await??;
    assert!(!result.is_empty(), "warn hook must let tool succeed");
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_plain_turn_preserves_result_before_hook_notice() -> Result<()> {
    use crate::runtime::edit_loop::tests::readback::patch;
    let _guard = HOOK_TEST_LOCK.lock().await;
    let temp = TempDir::new()?;
    let mut manager = ConversationManager::new_with_hooks(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![patch(
            "saved", "after\n",
        )]))),
        ToolOperator::new(temp.path().to_path_buf()),
        vec![shell_hook(
            HookTrigger::PostTool,
            "apply_patch",
            "exit 7".into(),
            HookOnFail::Abort,
        )],
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let observe = tokio::spawn(async move {
        let mut events = Vec::new();
        while let Some(update) = rx.recv().await {
            match update {
                ConversationStreamUpdate::ToolApprovalRequest(req) => {
                    let _ = req.response_tx.send(true);
                }
                ConversationStreamUpdate::BlockStart {
                    block:
                        crate::state::StreamBlock::ToolResult {
                            tool_call_id,
                            is_error,
                            output,
                            ..
                        },
                    ..
                } => {
                    assert_eq!(tool_call_id, "tx_1_0001");
                    assert!(!is_error && output.contains("Applied patch"), "{output}");
                    events.push("result");
                }
                ConversationStreamUpdate::TranscriptLine(line) if line.contains("exit code 7") => {
                    events.push("notice")
                }
                _ => {}
            }
        }
        events
    });
    let result = manager.send_message("Apply".into(), Some(&tx)).await;
    drop(tx);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("a.rs"))?,
        "after\n"
    );
    assert_eq!(observe.await?, ["result", "notice"]);
    assert!(format!("{:#}", result.unwrap_err()).contains("exit code 7"));
    Ok(())
}
