use super::*;

#[tokio::test]
async fn tool_approval_accept_deny_and_session_grant_auto_approve() {
    let mut ctx = setup_ctx();
    let mut mode = TuiMode::new();
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    mode.on_model_update(
        UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            call_id: None,
            tool_name: "read_file".to_string(),
            input_preview: "{}".to_string(),
            review: None,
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
            request_id: uuid::Uuid::new_v4().to_string(),
            call_id: None,
            tool_name: "read_file".to_string(),
            input_preview: "{}".to_string(),
            review: None,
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
            request_id: uuid::Uuid::new_v4().to_string(),
            call_id: None,
            tool_name: "run_command".to_string(),
            input_preview: "{}".to_string(),
            review: None,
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
async fn repository_preflight_requires_explicit_once_even_with_session_approval() {
    for automatic in [true, false] {
        for (key, accepted) in [("1", true), ("2", false), ("n", false)] {
            let mut ctx = setup_ctx();
            let mut mode = TuiMode::new();
            mode.overlay_state.auto_approve_session = automatic;
            mode.task_doc
                .info
                .active_grants
                .insert(Capability::Network, ApprovalScope::Task);
            let (response_tx, mut rx) = tokio::sync::oneshot::channel();
            mode.on_model_update(
                UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                    request_id: uuid::Uuid::new_v4().to_string(),
                    call_id: None,
                    tool_name: "repository_preflight".into(),
                    input_preview: "review repository access".into(),
                    review: None,
                    response_tx,
                }),
                &mut ctx,
            );
            assert_eq!(
                rx.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            );
            mode.on_user_input(key.to_string(), &mut ctx);
            assert_eq!(rx.await, Ok(accepted), "choice {key}");
            assert_eq!(mode.overlay_state.auto_approve_session, automatic);
        }
    }
}
