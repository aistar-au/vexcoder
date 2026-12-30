use super::*;

#[tokio::test]
async fn plan_06_bootstrap_can_continue_after_cancelling_a_tool() {
    for protocol in PROTOCOLS {
        let input = json!({"path":"unwritten","content":"held"});
        let mut session = Session::new(
            protocol,
            Some(tool_round(protocol, &[("write_file", input)])),
        )
        .await;
        session.ctx.start_pulse("first".into());
        let decision = tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if let UiUpdate::ToolApprovalRequest(request) =
                    session.updates.recv().await.unwrap()
                {
                    break request.response_tx;
                }
            }
        })
        .await
        .unwrap();
        session.ctx.cancel_pulse();
        drop(decision);
        session.until(is_complete).await;
        session.ctx.start_pulse("second".into());
        session.until(is_complete).await;
        session.ctx.shutdown_resources().await;
        assert_eq!(session.requests.lock().unwrap().len(), 2);
        assert_eq!(
            outcomes(&session.ctx).await,
            [PulseOutcome::Cancelled, PulseOutcome::Completed]
        );
        assert!(session.updates.try_recv().is_err());
        assert!(!session.workspace.path().join("unwritten").exists());
        session.server.abort();
    }
}
