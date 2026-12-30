use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::state::ConversationManager;
use crate::tools::ToolOperator;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::mpsc;

fn writer(root: &std::path::Path) -> ConversationManager {
    let call = json!({"index":0,"id":"write_a","type":"function","function":{
        "name":"write_file","arguments":json!({"path":"a","content":"approved"}).to_string()
    }});
    let reply = |delta, finish| {
        vec![format!(
            "data: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]})
        )]
    };
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![
        reply(json!({"tool_calls":[call]}), "tool_calls"),
        reply(json!({"content":"end"}), "stop"),
    ])));
    ConversationManager::new(client, ToolOperator::new(root.into()))
}

#[tokio::test]
async fn plan_11_approval_requires_a_controller() {
    enum Controller {
        Allow,
        Refuse,
        Absent,
        Closed,
        DropDecision,
    }
    use Controller::*;
    for controller in [Allow, Refuse, Absent, Closed, DropDecision] {
        let root = tempfile::tempdir().unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut task = writer(root.path());
        let path = root.path().join("a");
        if matches!(controller, Closed) {
            rx.close();
        }
        let sender = (!matches!(controller, Absent)).then_some(&tx);
        let turn = task.send_message("Write a".into(), sender);
        tokio::pin!(turn);
        let mut questions = 0;
        loop {
            tokio::select! {
                result = &mut turn => { let _ = result; break; }
                Some(event) = rx.recv() => {
                    if let crate::state::ConversationStreamUpdate::ToolApprovalRequest(request) = event {
                        questions += 1;
                        if !matches!(controller, DropDecision) {
                            request.response_tx.send(matches!(controller, Allow)).unwrap();
                        }
                    }
                }
            }
        }
        assert_eq!(
            questions,
            usize::from(!matches!(controller, Absent | Closed))
        );
        if matches!(controller, Allow) {
            assert_eq!(std::fs::read(path).unwrap(), b"approved");
        } else {
            assert!(!path.exists(), "a write requires a decision");
        }
    }
}

#[tokio::test]
async fn plan_11_approval_identity_starts_at_admission() {
    let root = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut task = writer(root.path());
    let turn = task.send_message("Write a".into(), Some(&tx));
    tokio::pin!(turn);
    let mut ids = std::collections::HashSet::new();
    loop {
        tokio::select! {
            result = &mut turn => { let _ = result; break; }
            Some(event) = rx.recv() => {
                if let crate::state::ConversationStreamUpdate::ToolApprovalRequest(req) = event {
                    let value = serde_json::to_value(&req).unwrap();
                    let id = value["request_id"].as_str().expect("the caller assigns the approval ID");
                    assert!(uuid::Uuid::parse_str(id).is_ok());
                    assert!(ids.insert(id.to_owned()));
                    req.response_tx.send(true).unwrap();
                }
            }
        }
    }
    assert_eq!(ids.len(), 1);
    assert_eq!(std::fs::read(root.path().join("a")).unwrap(), b"approved");
}

#[tokio::test]
async fn plan_11_approval_reuses_the_request_id_in_the_stream() {
    let mut fixture = super::Fixture::new().await;
    let (response_tx, mut answer) = tokio::sync::oneshot::channel();
    let request_id = uuid::Uuid::new_v4().to_string();
    let request = crate::state::ToolApprovalRequest {
        request_id: request_id.clone(),
        call_id: None,
        tool_name: "run_command".into(),
        input_preview: "private argument".into(),
        response_tx,
    };
    super::LocalApiMode::request_approval(&mut fixture.shared.lock().unwrap(), request);
    let event = fixture.event();
    assert_eq!(event["request_id"], request_id);
    assert!(!event.to_string().contains("private argument"));
    let decision = json!({
        "type":"approve_capability","task_id":fixture.task_id,
        "request_id":request_id,"scope":"once","capability":"run-command"
    });
    assert_eq!(fixture.post(&decision).await.0, super::StatusCode::OK);
    assert!(answer.try_recv().unwrap());
    assert_eq!(fixture.event()["request_id"], request_id);
    assert_eq!(fixture.post(&decision).await.0, super::StatusCode::CONFLICT);
}

#[tokio::test]
async fn plan_11_approval_records_resolution_before_waking_the_tool() {
    use std::sync::{Arc, Mutex};
    use std::task::Context;

    struct Observe {
        events: Mutex<tokio::sync::mpsc::Receiver<crate::local_api::delivery::Pending>>,
        first: Mutex<Option<serde_json::Value>>,
    }
    impl futures::task::ArcWake for Observe {
        fn wake_by_ref(observer: &Arc<Self>) {
            let frame = observer.events.lock().unwrap().try_recv().ok();
            *observer.first.lock().unwrap() =
                frame.map(|value| serde_json::from_str(&value).unwrap());
        }
    }

    for approve in [true, false] {
        let mut fixture = super::Fixture::new().await;
        let (request, mut response) = fixture.pending(approve);
        let observer = Arc::new(Observe {
            events: Mutex::new(std::mem::replace(
                &mut fixture.events,
                crate::local_api::delivery::channel().1,
            )),
            first: Mutex::new(None),
        });
        let waker = futures::task::waker(observer.clone());
        assert!(
            std::pin::Pin::new(&mut response)
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
        assert_eq!(fixture.post(&request).await.0, super::StatusCode::OK);
        assert_eq!(response.await.unwrap(), approve);
        let first = observer.first.lock().unwrap();
        let event = first
            .as_ref()
            .expect("resolution precedes the tool decision");
        assert_eq!(event["signal"]["type"], "approval_resolved");
        assert_eq!(event["request_id"], request["request_id"]);
        assert_eq!(event["signal"]["approved"], approve);
        assert!(observer.events.lock().unwrap().try_recv().is_err());
    }
}

#[tokio::test]
async fn plan_11_approval_requires_visible_repository_scope() {
    let mut fixture = super::Fixture::new().await;
    let (response_tx, answer) = tokio::sync::oneshot::channel();
    let request = crate::state::ToolApprovalRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        call_id: None,
        tool_name: "repository_preflight".into(),
        input_preview: "review repository access".into(),
        response_tx,
    };
    let offered =
        super::LocalApiMode::request_approval(&mut fixture.shared.lock().unwrap(), request);
    assert!(offered.is_none(), "v1 cannot show the repository scope");
    assert!(fixture.shared.lock().unwrap().pending_approvals.is_empty());
    let event = fixture.event();
    assert_eq!(event["signal"]["type"], "error");
    assert_eq!(event["signal"]["code"], "unsupported_scope");
    assert!(!event.to_string().contains("review repository access"));
    assert!(fixture.events.try_recv().is_err());
    assert!(!answer.await.unwrap_or(false));
}
