use super::*;
use crate::runtime::task_document::{PulseEntry, PulseOutcome};
use crate::state::ToolStatus;

#[test]
fn plan_00_worker_failure_preserves_only_current_round_results() {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        HashMap::new(),
    );
    manager.ensure_task_doc();
    manager.begin_turn_doc("first".into(), PulseToolPolicy::Default);
    let entries = &mut manager
        .task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap()
        .entries;
    entries.push(PulseEntry::ToolResult {
        step_id: 1,
        tool_call_id: "second".into(),
        tool_name: None,
        output: "unrelated earlier round".into(),
        is_error: false,
    });
    for (step_id, id) in [(2, "first"), (3, "second")] {
        entries.push(PulseEntry::ToolCall {
            step_id,
            id: id.into(),
            name: "write_file".into(),
            input: json!({}),
            status: ToolStatus::Executing,
        });
    }
    entries.push(PulseEntry::ToolResult {
        step_id: 4,
        tool_call_id: "first".into(),
        tool_name: None,
        output: "permission denied".into(),
        is_error: true,
    });
    manager.api_messages.push(ApiMessage {
        role: "assistant".into(),
        content: Content::Blocks(
            ["first", "second"]
                .map(|id| ContentBlock::ToolUse {
                    id: id.into(),
                    name: "write_file".into(),
                    input: json!({}),
                    metadata: None,
                })
                .into(),
        ),
        cache_hint: None,
    });
    manager.abandon_pulse(PulseOutcome::Failed {
        message: "private worker detail".into(),
    });
    manager.abandon_pulse(PulseOutcome::Cancelled);
    assert_eq!(manager.api_messages.len(), 2);
    let Content::Blocks(answers) = &manager.api_messages[1].content else {
        panic!("expected blocks")
    };
    assert_eq!(answers.len(), 2);
    assert!(
        matches!(&answers[0], ContentBlock::ToolResult{tool_use_id,content,is_error:true} if tool_use_id=="first" && content=="permission denied")
    );
    assert!(
        matches!(&answers[1], ContentBlock::ToolResult{tool_use_id,content,is_error:true} if tool_use_id=="second" && content.contains("Worker failed") && content.contains("outcome unknown") && !content.contains("private worker detail") && !content.contains("Cancelled"))
    );
    let turns = &manager.task_doc().unwrap().completed_turns;
    assert_eq!(turns.len(), 1);
    assert!(matches!(turns[0].outcome, PulseOutcome::Failed { .. }));
}

#[test]
fn plan_00_text_recovery_uses_only_current_round_starts() {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        HashMap::new(),
    );
    manager.ensure_task_doc();
    manager.begin_turn_doc("first".into(), PulseToolPolicy::Default);
    let call = |step_id, id: &str, status| PulseEntry::ToolCall {
        step_id,
        id: id.into(),
        name: "write_file".into(),
        input: json!({}),
        status,
    };
    let result = |step_id, id: &str, output: &str| PulseEntry::ToolResult {
        step_id,
        tool_call_id: id.into(),
        tool_name: None,
        output: output.into(),
        is_error: true,
    };
    let push = |manager: &mut ConversationManager, entry| {
        manager
            .task_doc
            .as_mut()
            .unwrap()
            .active_pulse
            .as_mut()
            .unwrap()
            .entries
            .push(entry);
    };
    push(&mut manager, call(1, "old", ToolStatus::Executing));
    push(&mut manager, result(2, "old", "earlier round"));
    manager.advance_round_start();
    push(&mut manager, call(3, "failed", ToolStatus::Executing));
    push(&mut manager, call(4, "held", ToolStatus::WaitingApproval));
    push(&mut manager, result(5, "failed", "permission denied"));
    manager.api_messages.push(ApiMessage {
        role: "assistant".into(),
        content: Content::Text("No call IDs in this text".into()),
        cache_hint: None,
    });
    manager.abandon_pulse(PulseOutcome::Cancelled);
    manager.abandon_pulse(PulseOutcome::Cancelled);
    assert_eq!(manager.api_messages.len(), 2);
    let reply = manager.api_messages.last().unwrap();
    assert_eq!(reply.role, "user");
    let Content::Text(text) = &reply.content else {
        panic!("expected text history");
    };
    assert_eq!(
        text,
        "tool_error write_file:\npermission denied\n\ntool_error write_file:\nCancelled before execution"
    );
}
