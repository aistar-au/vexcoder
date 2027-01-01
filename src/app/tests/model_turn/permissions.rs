use super::*;

#[test]
fn edit_command_grants_task_permissions_and_preserves_session_scope() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input("/edit refactor src/app.rs".to_string(), &mut ctx);
    assert_eq!(
        mode.task_doc.info.active_grants.get(&Capability::WriteFile),
        Some(&ApprovalScope::Task)
    );
    assert_eq!(
        mode.task_doc
            .info
            .active_grants
            .get(&Capability::ApplyPatch),
        Some(&ApprovalScope::Task)
    );
    assert_eq!(
        mode.task_doc
            .info
            .active_grants
            .get(&Capability::RunCommand),
        Some(&ApprovalScope::Task)
    );

    let mut mode2 = TuiMode::new();
    mode2
        .task_doc
        .info
        .active_grants
        .insert(Capability::WriteFile, ApprovalScope::Session);
    mode2
        .task_doc
        .info
        .active_grants
        .insert(Capability::RunCommand, ApprovalScope::Session);
    let mut ctx2 = setup_ctx();
    mode2.on_user_input("/edit refactor src/app.rs".to_string(), &mut ctx2);
    assert_eq!(
        mode2
            .task_doc
            .info
            .active_grants
            .get(&Capability::WriteFile),
        Some(&ApprovalScope::Session),
        "session scope must be preserved; must not be downgraded to task"
    );
    assert_eq!(
        mode2
            .task_doc
            .info
            .active_grants
            .get(&Capability::RunCommand),
        Some(&ApprovalScope::Session)
    );
}

#[test]
fn a_task_grant_for_patches_does_not_cover_a_commit() {
    for tool in ["git_add", "git_commit"] {
        let mut mode = TuiMode::new();
        let mut ctx = setup_ctx();
        let grants = &mut mode.task_doc.info.active_grants;
        grants.insert(Capability::ApplyPatch, ApprovalScope::Task);
        let (response_tx, mut rx) = tokio::sync::oneshot::channel::<bool>();
        mode.on_model_update(
            UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                call_id: None,
                tool_name: tool.to_string(),
                input_preview: "{}".to_string(),
                review: None,
                response_tx,
            }),
            &mut ctx,
        );
        assert!(
            rx.try_recv().is_err(),
            "{tool} ran without being asked about"
        );
        assert!(mode.overlay_state.pending_approval.is_some(), "{tool}");
    }
}

#[test]
fn a_git_change_is_asked_about_whatever_was_granted_before() {
    use crate::state::ToolApprovalRequest;
    for tool in ["git_add", "git_commit"] {
        for (automatic, key, accepted) in
            [(false, "1", true), (true, "1", true), (true, "2", false)]
        {
            let mut mode = TuiMode::new();
            let mut ctx = setup_ctx();
            mode.on_user_input("/edit refactor src/app.rs".to_string(), &mut ctx);
            mode.read_only_turn_active = false;
            mode.overlay_state.auto_approve_session = automatic;
            for &capability in crate::app::ALL_CAPABILITIES {
                let grants = &mut mode.task_doc.info.active_grants;
                grants.insert(capability, ApprovalScope::Task);
            }
            let (response_tx, mut rx) = tokio::sync::oneshot::channel::<bool>();
            mode.on_model_update(
                UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                    request_id: uuid::Uuid::new_v4().to_string(),
                    call_id: None,
                    tool_name: tool.to_string(),
                    input_preview: "{}".to_string(),
                    review: None,
                    response_tx,
                }),
                &mut ctx,
            );
            assert_eq!(
                rx.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty),
                "{tool} ran without being asked about"
            );
            mode.on_user_input(key.to_string(), &mut ctx);
            assert_eq!(rx.try_recv(), Ok(accepted), "{tool} {key}");
            assert_eq!(mode.overlay_state.auto_approve_session, automatic);
        }
    }
}

#[test]
fn a_git_change_cannot_be_granted_ahead() {
    let mut mode = TuiMode::new();
    for name in ["git-add", "git-commit session"] {
        mode.handle_allow_command(name);
    }
    assert!(mode.task_doc.info.active_grants.is_empty());
}
