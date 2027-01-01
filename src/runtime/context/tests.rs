use super::RuntimeContext;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::runtime::UiUpdate;
use crate::state::ConversationManager;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

mod early_stop;

#[tokio::test]
async fn start_pulse_dispatches_stream_delta_and_completion() {
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![vec![
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n".to_string(),
        "data: {\"choices\":[{\"delta\":{\"content\":\" world\"},\"finish_reason\":\"stop\"}]}\n\n"
            .to_string(),
    ]])));
    let mut ctx = RuntimeContext::new(
        ConversationManager::new_mock(client, HashMap::new()),
        tx,
        CancellationToken::new(),
    );
    ctx.start_pulse("test input".to_string());
    let mut saw_delta = false;
    let mut saw_complete = false;
    loop {
        match tokio::time::timeout(Duration::from_millis(500), rx.recv()).await {
            Ok(Some(UiUpdate::StreamDelta(_))) | Ok(Some(UiUpdate::StreamBlockDelta { .. })) => {
                saw_delta = true
            }
            Ok(Some(UiUpdate::PulseComplete)) => {
                saw_complete = true;
                break;
            }
            Ok(Some(UiUpdate::Error(e))) => panic!("error: {e}"),
            Ok(None) | Err(_) => break,
            _ => {}
        }
    }
    assert!(saw_delta && saw_complete);
}

#[test]
fn start_pulse_without_tokio_runtime_emits_error() {
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(
        ConversationManager::new_mock(
            ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
            HashMap::new(),
        ),
        tx,
        CancellationToken::new(),
    );
    ctx.start_pulse("test".to_string());
    match rx.try_recv().expect("expected error") {
        UiUpdate::Error(msg) => {
            assert!(msg.contains("requires active Tokio runtime"), "got: {msg}")
        }
        _ => panic!("expected UiUpdate::Error"),
    }
}

#[tokio::test]
async fn plan_10_delivery_waits_for_screen_capacity() {
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let ctx = RuntimeContext::new(
        ConversationManager::new_mock(client, HashMap::new()),
        tx,
        CancellationToken::new(),
    );
    let mut producer = tokio::spawn(async move {
        for n in 0..129 {
            ctx.emit_transcript_line(n.to_string()).await;
        }
    });
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut producer)
            .await
            .is_err()
    );
    for n in 0..129 {
        assert!(
            matches!(rx.recv().await,Some(UiUpdate::TranscriptLine(line)) if line==n.to_string())
        );
    }
    producer.await.unwrap();
}

#[tokio::test]
async fn plan_10_delivery_keeps_one_decision_for_a_large_preview() {
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let (response_tx, answer) = tokio::sync::oneshot::channel();
    let preview = "é雪".repeat(100_000);
    let request = crate::state::ToolApprovalRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        call_id: Some("tx_1_0001".into()),
        tool_name: "write_file".into(),
        input_preview: preview.clone(),
        review: None,
        response_tx,
    };
    let sender =
        tokio::spawn(async move { tx.publish(UiUpdate::ToolApprovalRequest(request)).await });
    let Some(UiUpdate::ToolApprovalRequest(restored)) = rx.recv().await else {
        panic!("expected one approval")
    };
    assert_eq!(restored.input_preview, preview);
    restored.response_tx.send(true).unwrap();
    assert!(answer.await.unwrap());
    sender.await.unwrap();
    assert!(rx.recv().await.is_none());
}

#[tokio::test]
async fn plan_06_bootstrap_admits_one_pulse_until_completion() {
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let reply = vec![
        "data: {\"choices\":[{\"delta\":{\"content\":\"one\"},\"finish_reason\":\"stop\"}]}\n\n"
            .to_string(),
    ];
    let script = Arc::new(MockApiClient::new(vec![reply.clone(), reply]));
    let mut ctx = RuntimeContext::new(
        ConversationManager::new_mock(ApiClient::new_mock(script.clone()), HashMap::new()),
        tx,
        CancellationToken::new(),
    );
    ctx.start_pulse("first".into());
    ctx.start_pulse("overlap".into());
    for i in 0..2 {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(update) = rx.recv().await {
                if matches!(update, UiUpdate::PulseComplete) {
                    return;
                }
            }
            panic!("missing completion");
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(script.remaining(), 1 - i);
        assert!(rx.try_recv().is_err());
        if i == 0 {
            ctx.start_pulse("next".into());
        }
    }
    ctx.shutdown_resources().await;
}
