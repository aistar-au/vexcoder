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
async fn repository_preflight_requires_explicit_once_even_with_session_approval() {
    let mut ctx = setup_ctx();
    let mut mode = TuiMode::new();
    mode.overlay_state.auto_approve_session = true;
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    mode.on_model_update(
        UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
            tool_name: "repository_preflight".into(),
            input_preview: "{}".into(),
            response_tx: tx,
        }),
        &mut ctx,
    );
    assert_eq!(
        rx.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
    );
    mode.on_user_input("2".into(), &mut ctx);
    assert_eq!(rx.await, Ok(false));
}

#[test]
fn repository_transport_failure_projects_only_a_typed_remedy() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input("check repository".into(), &mut ctx);
    mode.on_model_update(
        UiUpdate::StreamBlockStart {
            index: 0,
            block: StreamBlock::ToolCall {
                id: "probe".into(),
                name: "repository_preflight".into(),
                input: serde_json::json!({}),
                status: crate::state::ToolStatus::Executing,
            },
        },
        &mut ctx,
    );
    let failure = crate::git::admission::Failure::Transport;
    let signal = failure.signal("probe".into());
    let serialized = serde_json::to_string(&signal).unwrap();
    assert!(serialized.contains(&failure.to_string()));
    assert!(!serialized.contains("fixtureonly"));
    mode.task_doc_condenser
        .apply_runtime_signal(&mut mode.task_doc, signal);
    let transcript = mode.history_lines().join("\n");
    assert!(transcript.contains("failed"), "{transcript}");
    assert!(!transcript.contains("fixtureonly"));
}
