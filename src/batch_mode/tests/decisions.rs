use super::*;
use crate::state::ToolApprovalRequest;

fn batch(scope: Option<AutoApproveScope>) -> BatchMode {
    BatchMode::new(
        "decision".into(),
        BatchRunOpts {
            auto_approve: scope,
            ..Default::default()
        },
        None,
        None,
    )
}

#[cfg(unix)]
#[tokio::test]
async fn plan_11_approval_once_allows_only_the_first_write() {
    use crate::runtime::edit_loop::tests::{declared_rename, queued_edits};
    for (scope, expected) in [
        (AutoApproveScope::Once, "fn f(){let b=0;use_it(a);}\n"),
        (AutoApproveScope::Task, "fn f(){let b=0;use_it(b);}\n"),
    ] {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let manager = ConversationManager::new(
            crate::api::ApiClient::new_mock(queued_edits()),
            ToolOperator::new(root.into()),
        );
        let (tx, mut rx) = crate::runtime::inbox::channel();
        let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
        let mut config = Config::default_for_tui();
        config.working_dir = root.into();
        let mut mode = batch(Some(scope)).configured(&config, Default::default());
        mode.on_user_input(input, &mut ctx);
        let mut decisions = 0;
        while !mode.is_done() {
            let update = rx.recv().await.unwrap();
            if matches!(update, UiUpdate::ToolApprovalRequest(_)) {
                decisions += 1;
            }
            mode.on_model_update(update, &mut ctx);
        }
        assert_eq!(decisions, 2);
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            expected,
            "{scope:?}"
        );
        assert_eq!(
            mode.status() == &TaskStatus::Completed,
            scope == AutoApproveScope::Task
        );
    }
}

#[tokio::test]
async fn plan_11_approval_leaves_once_for_the_first_eligible_call() {
    for scope in [
        None,
        Some(AutoApproveScope::Once),
        Some(AutoApproveScope::Task),
    ] {
        let mut mode = batch(scope);
        let client = crate::api::ApiClient::new_mock(std::sync::Arc::new(
            crate::api::mock_client::MockApiClient::new(vec![]),
        ));
        let (tx, _rx) = crate::runtime::inbox::channel();
        let mut ctx = RuntimeContext::new(
            ConversationManager::new_mock(client, HashMap::new()),
            tx,
            CancellationToken::new(),
        );
        for (index, tool) in [
            "git_add",
            "git_commit",
            "git_push",
            "git_reset",
            "delete_file",
            "git_credential",
            "mcp.external",
            "apply_patch",
            "edit_file",
        ]
        .into_iter()
        .enumerate()
        {
            let (response_tx, rx) = tokio::sync::oneshot::channel();
            mode.on_model_update(
                UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                    request_id: uuid::Uuid::new_v4().to_string(),
                    call_id: Some(format!("request-{index}")),
                    tool_name: tool.into(),
                    input_preview: String::new(),
                    review: None,
                    response_tx,
                }),
                &mut ctx,
            );
            let expected = match scope {
                None => false,
                Some(AutoApproveScope::Once) => index == 7,
                Some(AutoApproveScope::Task) => index >= 7,
            };
            assert_eq!(rx.await.unwrap(), expected, "{scope:?} {tool}");
        }
    }
}
