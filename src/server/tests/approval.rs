use super::*;
use crate::app::runtime_tokio::sync::{mpsc, oneshot};
use crate::local_api::{ActiveTask, LocalApiMode, LocalApiTaskShared};
use crate::state::ToolApprovalRequest;
use serde_json::json;
use std::sync::{Mutex, atomic::AtomicBool};

struct Fixture {
    task_id: &'static str,
    state: LocalApiState,
    router: axum::Router,
    shared: Arc<Mutex<LocalApiTaskShared>>,
    events: mpsc::Receiver<crate::local_api::delivery::Pending>,
    _interrupts: mpsc::UnboundedReceiver<crate::local_api::FrontendCommand>,
}

impl Fixture {
    async fn new() -> Self {
        Self::for_task(LocalApiState::new(Config::default_for_tui()), "task-a").await
    }
    async fn for_task(state: LocalApiState, task_id: &'static str) -> Self {
        let (tx, mut events) = crate::local_api::delivery::channel();
        let (interrupt_tx, interrupts) = mpsc::unbounded_channel();
        let mut task =
            LocalApiTaskShared::new(task_id.into(), tx, Arc::new(AtomicBool::new(false)), 1024);
        task.turn_in_progress = true;
        let first = task.run.normalizer.start_pulse(1, None).unwrap();
        assert_eq!(
            &*events.try_recv().unwrap(),
            serde_json::to_string(&first).unwrap()
        );
        let shared = Arc::new(Mutex::new(task));
        state.tasks.lock().await.insert(
            task_id.into(),
            ActiveTask {
                interrupt_tx,
                shared: shared.clone(),
            },
        );
        Self {
            task_id,
            state: state.clone(),
            router: super::super::http::build_router_with_state(state),
            shared,
            events,
            _interrupts: interrupts,
        }
    }

    fn event(&mut self) -> Value {
        serde_json::from_str(&self.events.try_recv().unwrap()).unwrap()
    }

    fn pending(&mut self, approve: bool) -> (Value, oneshot::Receiver<bool>) {
        let (response_tx, rx) = oneshot::channel();
        LocalApiMode::request_approval(
            &mut self.shared.lock().unwrap(),
            ToolApprovalRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                call_id: None,
                tool_name: "run_command".into(),
                input_preview: "{}".into(),
                review: None,
                response_tx,
            },
        );
        let event = self.event();
        assert_eq!(event["signal"]["type"], "approval_request");
        assert_eq!(event["task_id"], self.task_id);
        assert_eq!(event["signal"]["scope"], "once");
        assert_eq!(event["signal"]["capability"], "run-command");
        let mut decision = json!({
            "type": "deny_capability",
            "task_id": self.task_id,
            "request_id": event["request_id"].as_str().unwrap(),
            "capability": "run-command"
        });
        if approve {
            decision["type"] = json!("approve_capability");
            decision["scope"] = json!("once");
        }
        (decision, rx)
    }

    async fn post(&self, body: &Value) -> (StatusCode, Value) {
        let uri = if body["type"] == "interrupt" {
            "/v1/interrupt"
        } else {
            "/v1/approve"
        };
        let response = self
            .router
            .clone()
            .oneshot(
                Request::post(uri)
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let data = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice(&data).unwrap())
    }
}

#[tokio::test]
async fn approval_acknowledges_only_live_receivers() {
    let mut fixture = Fixture::new().await;
    for approved in [true, false] {
        let (decision, mut rx) = fixture.pending(approved);
        let (status, body) = fixture.post(&decision).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["ok"], true);
        assert_eq!(rx.try_recv(), Ok(approved));
        let resolution = fixture.event();
        assert_eq!(resolution["signal"]["approved"], approved);
        assert_eq!(resolution["request_id"], decision["request_id"]);
    }
    for approved in [true, false] {
        let (decision, rx) = fixture.pending(approved);
        drop(rx);
        let (status, body) = fixture.post(&decision).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(
            body["type"]
                .as_str()
                .unwrap()
                .ends_with("/approval_consumer_unavailable")
        );
        let event = fixture.event();
        assert_eq!(event["task_id"], "task-a");
        assert_eq!(event["request_id"], decision["request_id"]);
        assert_eq!(event["signal"]["code"], "approval_consumer_unavailable");
        assert_eq!(fixture.post(&decision).await.0, StatusCode::CONFLICT);
        assert!(fixture.events.try_recv().is_err());
    }
}

#[tokio::test]
async fn stale_and_mismatched_decisions_preserve_the_current_receiver() {
    let mut fixture = Fixture::new().await;
    for approved in [false, true] {
        let (old, receiver) = fixture.pending(approved);
        assert_eq!(fixture.post(&old).await.0, StatusCode::OK);
        drop(receiver);
        let first = fixture.event();
        let (current, mut receiver) = fixture.pending(approved);
        assert_ne!(old["request_id"], current["request_id"]);
        for (key, value, status) in [
            (
                "request_id",
                old["request_id"].clone(),
                StatusCode::CONFLICT,
            ),
            ("task_id", json!("task-b"), StatusCode::NOT_FOUND),
            ("capability", json!("write-file"), StatusCode::CONFLICT),
            ("scope", json!("session"), StatusCode::CONFLICT),
        ] {
            if !approved && key == "scope" {
                continue;
            }
            let mut wrong = current.clone();
            wrong[key] = value;
            let (actual, problem) = fixture.post(&wrong).await;
            assert_eq!(actual, status);
            if status == StatusCode::CONFLICT {
                assert!(
                    problem["type"]
                        .as_str()
                        .unwrap()
                        .ends_with("/no_pending_approval")
                );
            }
            assert_eq!(
                receiver.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            );
            assert!(fixture.events.try_recv().is_err());
        }
        let (left, right) = {
            let tasks = fixture.state.tasks.lock().await;
            let both = async { tokio::join!(fixture.post(&current), fixture.post(&current)) };
            tokio::pin!(both);
            assert!(futures::poll!(&mut both).is_pending());
            drop(tasks);
            both.await
        };
        let mut statuses = [left.0, right.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
        assert_eq!(receiver.try_recv(), Ok(approved));
        let event = fixture.event();
        assert_eq!(event["signal"]["type"], "approval_resolved");
        assert_eq!(event["signal"]["scope"], "once");
        assert_eq!(event["signal"]["capability"], "run-command");
        assert_eq!(event["signal"]["approved"], approved);
        assert_eq!(event["task_id"], "task-a");
        assert_eq!(event["request_id"], current["request_id"]);
        assert_eq!(event["seq"], first["seq"].as_u64().unwrap() + 2);
        assert!(fixture.events.try_recv().is_err());
    }
}

#[tokio::test]
async fn interrupt_retires_pending_decision_before_acknowledgement() {
    let mut fixture = Fixture::new().await;
    let (decision, mut receiver) = fixture.pending(true);
    let interrupt = json!({"type":"interrupt","task_id":"task-a","request_id":"interrupt-a"});
    // Queue both HTTP requests behind the task lock, with cancellation first.
    {
        let tasks = fixture.state.tasks.lock().await;
        let cancel = fixture.post(&interrupt);
        let submit = fixture.post(&decision);
        tokio::pin!(cancel, submit);
        assert!(futures::poll!(&mut cancel).is_pending());
        assert!(futures::poll!(&mut submit).is_pending());
        drop(tasks);
        assert_eq!(cancel.await.0, StatusCode::OK);
        let (status, problem) = submit.await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert!(
            problem["type"]
                .as_str()
                .unwrap()
                .ends_with("/no_pending_approval")
        );
    }
    assert_eq!(fixture.post(&decision).await.0, StatusCode::CONFLICT);
    assert_eq!(
        receiver.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    );
    assert!(fixture.events.try_recv().is_err());
}

#[tokio::test]
async fn acknowledgement_alone_cannot_run_the_consumer_action() {
    let mut fixture = Fixture::new().await;
    let workspace = tempfile::tempdir().unwrap();
    let marker = workspace.path().join("consumed");
    // Stand in for a guarded tool with a local file write.
    let consume = |mut receiver: oneshot::Receiver<bool>| {
        if receiver.try_recv() == Ok(true) {
            std::fs::write(&marker, "allowed").unwrap();
        }
    };
    let (approve, receiver) = fixture.pending(true);
    assert_eq!(fixture.post(&approve).await.0, StatusCode::OK);
    drop(receiver);
    assert_eq!(fixture.event()["request_id"], approve["request_id"]);
    assert!(!marker.exists());
    let (deny, receiver) = fixture.pending(false);
    assert_eq!(fixture.post(&deny).await.0, StatusCode::OK);
    consume(receiver);
    assert_eq!(fixture.event()["signal"]["approved"], false);
    assert!(!marker.exists());
    let (approve, receiver) = fixture.pending(true);
    assert_eq!(fixture.post(&approve).await.0, StatusCode::OK);
    assert!(!marker.exists());
    consume(receiver);
    assert!(marker.exists());
}

#[tokio::test]
async fn overlapping_approvals_are_independently_addressable() {
    let mut fixture = Fixture::new().await;
    let (first, mut a) = fixture.pending(true);
    let (second, mut b) = fixture.pending(false);
    assert_eq!(fixture.post(&second).await.0, StatusCode::OK);
    assert_eq!(fixture.event()["request_id"], second["request_id"]);
    assert_eq!(b.try_recv(), Ok(false));
    assert_eq!(fixture.post(&second).await.0, StatusCode::CONFLICT);
    assert_eq!(a.try_recv(), Err(oneshot::error::TryRecvError::Empty));
    assert_eq!(fixture.post(&first).await.0, StatusCode::OK);
    assert_eq!(fixture.event()["request_id"], first["request_id"]);
    assert_eq!(a.try_recv(), Ok(true));
}

#[tokio::test]
async fn approval_id_is_scoped_to_its_task() {
    let mut fixture = Fixture::new().await;
    let mut other = Fixture::for_task(fixture.state.clone(), "task-b").await;
    let (first, mut a) = fixture.pending(true);
    let (second, mut b) = other.pending(true);
    let mut wrong = first.clone();
    wrong["task_id"] = json!("task-b");
    assert_eq!(fixture.post(&wrong).await.0, StatusCode::CONFLICT);
    assert_eq!(a.try_recv(), Err(oneshot::error::TryRecvError::Empty));
    assert_eq!(b.try_recv(), Err(oneshot::error::TryRecvError::Empty));
    assert!(fixture.events.try_recv().is_err());
    assert!(other.events.try_recv().is_err());
    assert_eq!(fixture.post(&second).await.0, StatusCode::OK);
    assert_eq!(other.event()["task_id"], "task-b");
    assert_eq!(b.try_recv(), Ok(true));
    assert_eq!(a.try_recv(), Err(oneshot::error::TryRecvError::Empty));
}

mod dispatch;
mod expiry;
mod git_review;
