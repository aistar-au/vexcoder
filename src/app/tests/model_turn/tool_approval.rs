use super::*;

#[tokio::test]
async fn tool_approval_accept_deny_and_session_grant_auto_approve() {
    let mut ctx = setup_ctx();
    let mut mode = TuiMode::new();
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    mode.on_model_update(
        UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
            tool_name: "read_file".to_string(),
            input_preview: "{}".to_string(),
            response_tx: tx,
        }),
        &mut ctx,
    );
    mode.on_user_input("1".to_string(), &mut ctx);
    assert!(
        rx.await.expect("response must resolve"),
        "input '1' must approve"
    );

    let mut ctx2 = setup_ctx();
    let mut mode2 = TuiMode::new();
    let (tx2, rx2) = tokio::sync::oneshot::channel::<bool>();
    mode2.on_model_update(
        UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
            tool_name: "read_file".to_string(),
            input_preview: "{}".to_string(),
            response_tx: tx2,
        }),
        &mut ctx2,
    );
    mode2.on_user_input("n".to_string(), &mut ctx2);
    assert!(
        !rx2.await.expect("response must resolve"),
        "input 'n' must deny"
    );

    let mut ctx3 = setup_ctx();
    let mut mode3 = TuiMode::new();
    mode3
        .task_doc
        .info
        .active_grants
        .insert(Capability::RunCommand, ApprovalScope::Session);
    let (tx3, rx3) = tokio::sync::oneshot::channel::<bool>();
    mode3.on_model_update(
        UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
            tool_name: "run_command".to_string(),
            input_preview: "{}".to_string(),
            response_tx: tx3,
        }),
        &mut ctx3,
    );
    assert!(
        rx3.await.expect("response must resolve"),
        "session grant must auto-approve"
    );
}

#[tokio::test]
async fn plan_05_session_grant_covers_every_tool_of_its_class() {
    let grants = [
        (Capability::ReadFile, "codebase_search"),
        (Capability::ReadFile, "search_content"),
        (Capability::RunCommand, "bash"),
    ];
    for (capability, tool) in grants {
        for granted in [true, false] {
            let mut ctx = setup_ctx();
            let mut mode = TuiMode::new();
            let grants = &mut mode.task_doc.info.active_grants;
            // A grant of another class must not help.
            grants.insert(Capability::WriteFile, ApprovalScope::Session);
            if granted {
                grants.insert(capability, ApprovalScope::Session);
            }
            let (response_tx, mut answer) = tokio::sync::oneshot::channel::<bool>();
            let request = ToolApprovalRequest {
                tool_name: tool.to_string(),
                input_preview: "{}".to_string(),
                response_tx,
            };
            mode.on_model_update(UiUpdate::ToolApprovalRequest(request), &mut ctx);
            assert_eq!(answer.try_recv().is_ok(), granted, "{tool}");
        }
    }
}
