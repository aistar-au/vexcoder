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

fn round(manager: &mut ConversationManager, id: &str, name: &str, input: &str, output: &str) {
    manager.advance_round_start();
    let entries = &mut manager
        .task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap()
        .entries;
    entries.push(PulseEntry::ToolCall {
        step_id: 0,
        id: id.into(),
        name: name.into(),
        input: json!({ "value": input }),
        status: ToolStatus::Complete,
    });
    entries.push(PulseEntry::ToolResult {
        step_id: 0,
        tool_call_id: id.into(),
        tool_name: None,
        output: output.into(),
        is_error: false,
    });
}

fn manager_in_pulse() -> ConversationManager {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        HashMap::new(),
    );
    manager.ensure_task_doc();
    manager.begin_turn_doc("question".into(), PulseToolPolicy::Default);
    manager
}

#[test]
fn plan_05_progress_is_a_new_result_for_a_call() {
    let mut manager = manager_in_pulse();
    for (id, name, input, output, progress) in [
        ("1", "read", "a", "old text", true),
        ("2", "write", "x", "ok", true),
        ("3", "read", "a", "new text", true),
        ("4", "write", "x", "ok", false),
        ("5", "read", "a", "new text", false),
        ("6", "read", "a", "old text", false),
        ("7", "read", "b", "old text", true),
        // The same ID as an earlier call changes nothing.
        ("1", "read", "a", "new text", false),
    ] {
        round(&mut manager, id, name, input, output);
        assert_eq!(manager.round_made_progress(), progress, "{id} {name}");
    }
}

#[test]
fn plan_05_progress_starts_new_in_every_pulse() {
    let mut manager = manager_in_pulse();
    round(&mut manager, "1", "read", "a", "text");
    round(&mut manager, "2", "read", "a", "text");
    assert!(!manager.round_made_progress());
    manager.finish_turn_doc(PulseOutcome::Completed, Default::default());
    manager.begin_turn_doc("next question".into(), PulseToolPolicy::Default);
    round(&mut manager, "3", "read", "a", "text");
    assert!(manager.round_made_progress());
}

#[test]
fn plan_08_reading_a_removed_result_again_is_no_repeat() {
    let mut manager = manager_in_pulse();
    round(&mut manager, "1", "read_file", "a", "text");
    round(&mut manager, "2", "run_command", "b", "text");
    manager.results_left_the_prompt();
    for (id, name, input, progress) in [
        ("3", "read_file", "a", true),
        ("4", "read_file", "a", false),
        // Only reads are free to run again.
        ("5", "run_command", "b", false),
    ] {
        round(&mut manager, id, name, input, "text");
        assert_eq!(manager.round_made_progress(), progress, "{id}");
    }
    manager.finish_turn_doc(PulseOutcome::Completed, Default::default());
    manager.begin_turn_doc("next question".into(), PulseToolPolicy::Default);
    assert_eq!(manager.progress_start, 0);
}

#[test]
fn plan_05_progress_check_cost() {
    let mut manager = manager_in_pulse();
    let text = "x".repeat(40_000);
    for index in 0..64 {
        round(
            &mut manager,
            &index.to_string(),
            "read",
            "a",
            &format!("{text}{index}"),
        );
    }
    let start = std::time::Instant::now();
    assert!(manager.round_made_progress());
    println!("64 rounds, 40,000 characters each: {:?}", start.elapsed());
}

#[test]
fn plan_05_question_stays_when_history_is_shortened() {
    let mut manager = manager_in_pulse();
    let message = |role: &str, text: String| ApiMessage {
        role: role.into(),
        content: Content::Text(text),
        cache_hint: None,
    };
    manager.api_messages = vec![
        message("user", "older".into()),
        message("assistant", "older".into()),
        message("user", "question".into()),
    ];
    let mut anchor = 2;
    for index in 0..20 {
        manager
            .api_messages
            .push(message("assistant", format!("call {index}")));
        manager
            .api_messages
            .push(message("user", format!("result {index}")));
        if index % 5 == 4 {
            put_under_pressure(&mut manager);
        }
        anchor = manager.admit_request(anchor, 0).unwrap().question;
        assert!(
            matches!(&manager.api_messages[anchor].content, Content::Text(t) if t.starts_with("question"))
        );
        assert_eq!(manager.api_messages[anchor + 1].role, "assistant");
    }
    assert!(manager.api_messages.len() < 43, "something was removed");
}

/// A read that says that its text is there already is the same answer once more.
#[test]
fn a_read_with_nothing_new_is_no_progress() {
    let mut manager = manager_in_pulse();
    let known = "No changes since last read of a.rs lines 1-2. The text is in an earlier result.";
    round(
        &mut manager,
        "1",
        "read_file",
        "a",
        "(a.rs: lines 1-2 of 2)\nx\ny",
    );
    round(&mut manager, "2", "read_file", "a", known);
    assert!(!manager.round_made_progress());
    // After the text left the prompt it is given again.
    manager.results_left_the_prompt();
    round(
        &mut manager,
        "3",
        "read_file",
        "a",
        "(a.rs: lines 1-2 of 2)\nx\ny",
    );
    assert!(manager.round_made_progress());
}
