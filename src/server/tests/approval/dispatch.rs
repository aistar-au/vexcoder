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
