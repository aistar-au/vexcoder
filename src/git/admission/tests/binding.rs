use super::*;

#[tokio::test]
async fn plan_11_approval_repository_rechecks_scope_and_policy() {
    use crate::runtime::UiUpdate;
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (tools, scope) = fixture(cwd);
    let policy = FileApprovalPolicy::default();
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let mut ids = std::collections::HashSet::new();
    for change in 0..=7 {
        let binding = Binding::request(&scope, &policy, &tx).await.unwrap();
        let UiUpdate::ToolApprovalRequest(req) = rx.try_recv().unwrap() else {
            panic!("expected an approval")
        };
        assert!(ids.insert(req.request_id));
        assert_eq!(req.tool_name, "repository_preflight");
        for field in ["work", HOST, "operator", "team/project", "repository_read"] {
            assert!(req.input_preview.contains(field), "{field}");
        }
        let mut effective = scope.clone();
        let mut current = policy.clone();
        match change {
            0 => effective.task = "elsewhere".into(),
            1 => effective.host = "other.invalid".into(),
            2 => effective.account = "other".into(),
            3 => effective.repository = "team/other".into(),
            4 => {
                effective.operation = Operation::McpHandshake {
                    server: "other".into(),
                    transport: McpTransport::Http,
                }
            }
            5 => {
                let path = cwd.join("policy.toml");
                fs::write(&path, "[capabilities]\nnetwork='deny'").unwrap();
                current = FileApprovalPolicy::load_from_file(&path).unwrap();
            }
            _ => {}
        }
        req.response_tx.send(change != 6).unwrap();
        let result = binding.redeem(&effective, &current).await;
        if change < 7 {
            assert!(matches!(result, Err(Failure::Denied)));
            assert!(!cwd.join("calls").exists());
        } else {
            tools
                .check(cwd, &effective, Some(result.unwrap()), &current)
                .await
                .unwrap();
            let calls = fs::read_to_string(cwd.join("calls")).unwrap();
            assert_eq!(calls.matches("repos/team/project").count(), 1);
        }
    }
}

#[tokio::test]
async fn plan_11_approval_repository_cancel_and_closed_controller() {
    use crate::runtime::UiUpdate;
    let dir = tempfile::tempdir().unwrap();
    let (_, scope) = fixture(dir.path());
    let op = crate::tools::ToolOperator::new(dir.path().to_owned());
    let policy = FileApprovalPolicy::default();
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let (stop, wait) = tokio::sync::oneshot::channel();
    let run = op.verify_repository(&scope, &policy, &tx, async { wait.await.unwrap() });
    tokio::pin!(run);
    assert!(futures::poll!(&mut run).is_pending());
    let UiUpdate::ToolApprovalRequest(req) = rx.try_recv().unwrap() else {
        panic!("expected an approval")
    };
    stop.send(()).unwrap();
    req.response_tx.send(true).unwrap();
    assert_eq!(run.await, Err(Failure::Cancelled));
    drop(rx);
    assert_eq!(
        op.verify_repository(&scope, &policy, &tx, std::future::pending())
            .await,
        Err(Failure::Denied)
    );
    assert!(!dir.path().join("calls").exists());
}

#[tokio::test]
async fn plan_11_approval_asks_only_for_an_eligible_repository_read() {
    let dir = tempfile::tempdir().unwrap();
    let (_, original) = fixture(dir.path());
    let (tx, mut rx) = crate::runtime::inbox::channel();
    for case in 0..5 {
        let mut scope = original.clone();
        match case {
            0 => scope.task.clear(),
            1 => scope.host = "other.invalid".into(),
            2 => scope.account = "a\nb".into(),
            3 => scope.repository = "owner/../other".into(),
            _ => {
                scope.operation = Operation::McpHandshake {
                    server: dir.path().join("server"),
                    transport: McpTransport::Stdio,
                }
            }
        }
        assert!(
            Binding::request(&scope, &FileApprovalPolicy::default(), &tx)
                .await
                .is_err()
        );
        assert!(rx.try_recv().is_err());
    }
}
