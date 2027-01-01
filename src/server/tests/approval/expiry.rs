use super::*;
use std::time::Duration;
use tokio::time::advance;

#[tokio::test(start_paused = true)]
async fn plan_11_approval_accepts_at_599_and_expires_at_600() {
    for seconds in [599, 600] {
        let mut f = Fixture::new().await;
        let (request, mut rx) = f.pending(true);
        advance(Duration::from_secs(seconds)).await;
        let status = f.post(&request).await.0;
        if seconds == 599 {
            assert_eq!(status, StatusCode::OK);
            assert!(rx.try_recv().unwrap());
        } else {
            assert_eq!(status, StatusCode::CONFLICT);
            assert!(rx.try_recv().is_err());
            assert_eq!(f.event()["signal"]["code"], "approval_expired");
            assert_eq!(f.event()["signal"]["status"], "failed");
        }
        assert_eq!(f.post(&request).await.0, StatusCode::CONFLICT);
        assert!(f.events.try_recv().is_err() || seconds == 599);
    }
}

#[tokio::test(start_paused = true)]
async fn plan_11_approval_expires_even_without_a_reply() {
    let mut fixture = Fixture::new().await;
    let mode = LocalApiMode::new(fixture.shared.clone());
    let (response_tx, mut reply) = oneshot::channel();
    mode.schedule_approval(
        &mut fixture.shared.lock().unwrap(),
        ToolApprovalRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            call_id: None,
            tool_name: "run_command".into(),
            input_preview: "{}".into(),
            review: None,
            response_tx,
        },
    );
    assert_eq!(fixture.event()["signal"]["type"], "approval_request");
    tokio::task::yield_now().await;
    advance(Duration::from_secs(599)).await;
    assert!(matches!(
        reply.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    advance(Duration::from_secs(1)).await;
    tokio::task::yield_now().await;
    assert!(fixture.shared.lock().unwrap().pending_approvals.is_empty());
    assert!(matches!(
        reply.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ));
    assert_eq!(fixture.event()["signal"]["code"], "approval_expired");
    assert_eq!(fixture.event()["signal"]["status"], "failed");
    assert!(fixture.events.try_recv().is_err());
}
