use super::*;
use crate::git::admission::{Operation, Scope};

fn scope() -> Scope {
    Scope {
        task: "task-a".into(),
        host: "github.com".into(),
        account: "operator".into(),
        repository: "team/project".into(),
        operation: Operation::RepositoryRead,
    }
}

#[tokio::test]
async fn repository_approval_is_bound_to_the_live_request() {
    let mut f = Fixture::new().await;
    let request = scope();
    for approved in [false, true] {
        let (prompt, pending) =
            crate::state::ToolApprovalRequest::repository_preflight(&request).unwrap();
        assert_eq!(
            serde_json::from_str::<Scope>(&prompt.input_preview).unwrap(),
            request
        );
        LocalApiMode::request_approval(&mut f.shared.lock().unwrap(), prompt);
        let event = f.event();
        let schema: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/schemas/runtime_envelope_v1.json"
        )))
        .unwrap();
        jsonschema::validator_for(&schema)
            .unwrap()
            .validate(&event)
            .unwrap();
        assert_eq!(event["signal"]["capability"], "network");
        assert_eq!(event["signal"]["repository_scope"], json!(request));
        let mut decision = json!({
            "type": "deny_capability", "task_id": "task-a",
            "request_id": event["request_id"], "capability": "network"
        });
        if approved {
            decision["type"] = json!("approve_capability");
            decision["scope"] = json!("once");
        }
        assert_eq!(f.post(&decision).await.0, StatusCode::OK);
        assert_eq!(f.event()["signal"]["approved"], approved);
        assert_eq!(f.post(&decision).await.0, StatusCode::CONFLICT);
        assert_eq!(pending.await, Ok(approved));
    }
}

#[tokio::test]
async fn repository_approval_cannot_cross_task_registries() {
    let mut f = Fixture::new().await;
    let mut request = scope();
    request.task = "task-b".into();
    let (prompt, pending) =
        crate::state::ToolApprovalRequest::repository_preflight(&request).unwrap();
    LocalApiMode::request_approval(&mut f.shared.lock().unwrap(), prompt);
    assert!(f.shared.lock().unwrap().pending_approvals.is_empty());
    assert!(f.events.try_recv().is_err());
    assert!(pending.await.is_err());
}

#[tokio::test]
async fn same_task_repository_decisions_cannot_cross_scopes_or_replay() {
    let mut f = Fixture::new().await;
    let first = scope();
    let mut second = first.clone();
    second.repository = "team/second".into();
    let mut pending = Vec::new();
    for planned in [&first, &second] {
        let (prompt, receiver) = ToolApprovalRequest::repository_preflight(planned).unwrap();
        LocalApiMode::request_approval(&mut f.shared.lock().unwrap(), prompt);
        let event = f.event();
        let id = event["request_id"].as_str().unwrap().to_owned();
        let shared = f.shared.lock().unwrap();
        assert_eq!(
            shared.pending_approvals[&id].repository_scope.as_deref(),
            Some(planned)
        );
        pending.push((id, receiver));
    }
    let (b, mut second_rx) = pending.pop().unwrap();
    let (a, mut first_rx) = pending.pop().unwrap();
    assert_ne!(a, b);
    let allow_second = json!({"type":"approve_capability","request_id":b,
        "task_id":"task-a","scope":"once","capability":"network"});
    assert_eq!(f.post(&allow_second).await.0, StatusCode::OK);
    assert_eq!(second_rx.try_recv(), Ok(true));
    assert_eq!(
        first_rx.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    );
    assert_eq!(f.post(&allow_second).await.0, StatusCode::CONFLICT);
    assert_eq!(
        first_rx.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    );
    let deny_first = json!({"type":"deny_capability","request_id":a,
        "task_id":"task-a","capability":"network"});
    assert_eq!(f.post(&deny_first).await.0, StatusCode::OK);
    assert_eq!(first_rx.try_recv(), Ok(false));
    assert!(f.shared.lock().unwrap().pending_approvals.is_empty());
}
