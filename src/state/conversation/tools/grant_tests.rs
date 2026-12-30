use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient, stream::text_normaliser::ArgumentSource};
use serde_json::json;

fn call(id: &str, tool: &str, content: &str) -> CheckedCall {
    CheckedCall::new(
        id,
        tool,
        json!({"path":"a","content":content}),
        ArgumentSource::Json,
        ToolPolicy::Full,
        &[],
    )
    .unwrap()
}

#[test]
fn plan_11_approval_redeems_only_the_reviewed_call() {
    let root = tempfile::tempdir().unwrap();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(Vec::new())));
    let mut task = ConversationManager::new(client, ToolOperator::new(root.path().into()));
    task.bind_task("a", None);
    task.begin_turn_doc("write".into(), PulseToolPolicy::Default);
    let original = call("one", "write_file", "approved");
    let grant = || Grant::new(&task, &original);
    assert!(grant().redeem(&task, &original));
    assert!(!grant().redeem(&task, &call("two", "write_file", "approved")));
    assert!(!grant().redeem(&task, &call("one", "apply_patch", "approved")));
    assert!(!grant().redeem(&task, &call("one", "write_file", "different")));
    let changed = grant();
    let pulse = task
        .task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap();
    pulse.tool_policy = PulseToolPolicy::TestsOnlyMutations;
    assert!(!changed.redeem(&task, &original));
    let next = Grant::new(&task, &original);
    task.task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap()
        .turn_index += 1;
    assert!(!next.redeem(&task, &original));
    let other = Grant::new(&task, &original);
    task.bind_task("b", None);
    assert!(!other.redeem(&task, &original));
    let replaced = Grant::new(&task, &original);
    task.client = Arc::new(ApiClient::new_mock(Arc::new(
        MockApiClient::new(Vec::new()),
    )));
    assert!(!replaced.redeem(&task, &original));
    let cancelled = Grant::new(&task, &original);
    task.cancel.cancel();
    assert!(!cancelled.redeem(&task, &original));
    assert!(!root.path().join("a").exists());
}

#[tokio::test]
async fn plan_11_approval_changed_argument_stops_before_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(Vec::new())));
    let mut task = ConversationManager::new(client, ToolOperator::new(root.path().into()));
    task.bind_task("a", None);
    task.begin_turn_doc("write".into(), PulseToolPolicy::Default);
    let original = call("one", "write_file", "approved");
    let changed = call("one", "write_file", "different");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let approve = async {
        let Some(ConversationStreamUpdate::ToolApprovalRequest(request)) = rx.recv().await else {
            panic!("expected one decision")
        };
        request.response_tx.send(true).unwrap();
    };
    let (decision, ()) = tokio::join!(
        task.request_tool_approval(&original, &[], None, Some(&tx)),
        approve
    );
    let grant = decision.expect("approved");
    let result = task
        .execute_proposal(
            &mut Produced::default(),
            (&changed, Some(grant)),
            Duration::from_secs(2),
            None,
            None,
            Default::default(),
        )
        .await;
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("changed after approval")
    );
    assert!(!root.path().join("a").exists());
}
