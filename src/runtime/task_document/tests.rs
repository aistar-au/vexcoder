use std::collections::HashMap;

use crate::runtime::ModelBackendKind;
use crate::runtime::task_state::TaskStatus;
use crate::state::PulseToolPolicy;
use crate::usage::PulseTokens;

use super::{
    AssistantBlockEntry, AssistantPhase, PulseEntry, PulseOutcome, TaskDocumentCondenser, TaskInfo,
};

fn test_meta() -> TaskInfo {
    TaskInfo {
        id: "test-task-01".to_string(),
        status: TaskStatus::Ready,
        parent_task_id: None,
        agent_id: None,
        worktree_path: None,
        branch_name: None,
        instructions_path: None,
        model_name: "test-model".to_string(),
        model_backend: ModelBackendKind::LocalRuntime,
        model_url: "https://api.example.com".to_string(),
        started_at_ms: Some(1000),
        updated_at_ms: 1000,
        last_heartbeat_ms: None,
        active_grants: HashMap::new(),
        next_step_id: 1,
    }
}

#[test]
fn task_document_lifecycle_begin_turn_finish_and_tool_tracking() {
    let condenser = TaskDocumentCondenser::new();
    let mut doc = condenser.begin_task(test_meta());
    assert!(doc.completed_turns.is_empty() && doc.active_pulse.is_none());

    condenser.begin_turn(
        &mut doc,
        "analyze the output".to_string(),
        2000,
        PulseToolPolicy::Default,
    );
    let active = doc.active_pulse.as_ref().expect("active pulse");
    assert_eq!(active.input, "analyze the output");
    assert!(matches!(active.entries[0], PulseEntry::UserInput { .. }));

    let summary = condenser.finish_turn(
        &mut doc,
        PulseOutcome::Completed,
        PulseTokens::default(),
        3000,
    );
    assert!(doc.active_pulse.is_none());
    assert_eq!(doc.completed_turns.len(), 1);
    assert!(summary.active_turn_changed && summary.task_status_changed);
}

#[test]
fn project_working_set_copies_pulse_fields() {
    let condenser = TaskDocumentCondenser::new();
    let mut doc = condenser.begin_task(test_meta());
    condenser.begin_turn(
        &mut doc,
        "distinctive project objective".to_string(),
        2000,
        PulseToolPolicy::Default,
    );
    if let Some(active) = doc.active_pulse.as_mut() {
        active.changed_files.insert("src/app/pulse.rs".to_string());
        active.entries.push(PulseEntry::AssistantBlock {
            step_id: 99,
            block: AssistantBlockEntry {
                block_index: 0,
                phase: AssistantPhase::Final,
                content: "verified projection".to_string(),
                collapsed: false,
                streaming: false,
            },
        });
    }
    let record = condenser.project_working_set(&doc);
    assert_eq!(record.objective, "distinctive project objective");
    assert_eq!(record.next_action, "distinctive project objective");
    assert!(
        record
            .changed_paths
            .iter()
            .any(|change| change.path.ends_with("src/app/pulse.rs"))
    );
    assert_eq!(
        record.verified_results,
        vec!["verified projection".to_string()]
    );
}

#[test]
fn write_working_set_keeps_prior_objective() {
    let dir = tempfile::TempDir::new().unwrap();
    let condenser = TaskDocumentCondenser::new();
    let mut doc = condenser.begin_task(test_meta());
    condenser.begin_turn(
        &mut doc,
        "original durable objective".to_string(),
        2000,
        PulseToolPolicy::Default,
    );
    condenser.finish_turn(
        &mut doc,
        PulseOutcome::Completed,
        PulseTokens::default(),
        3000,
    );
    condenser
        .write_working_set(&doc, dir.path())
        .expect("first write");

    doc.completed_turns.clear();
    condenser.begin_turn(
        &mut doc,
        "post-compact unrelated input".to_string(),
        4000,
        PulseToolPolicy::Default,
    );
    condenser.finish_turn(
        &mut doc,
        PulseOutcome::Completed,
        PulseTokens::default(),
        5000,
    );
    let written = condenser
        .write_working_set(&doc, dir.path())
        .expect("second write");
    assert_eq!(written.objective, "original durable objective");
    assert_eq!(written.next_action, "post-compact unrelated input");
    let loaded =
        crate::runtime::WorkingSetRecord::load(dir.path(), &doc.info.id).expect("reload sidecar");
    assert_eq!(loaded.objective, "original durable objective");
}

#[test]
fn plan_04_replay() {
    use crate::runtime::{RuntimeEnvelope, task_run::Replay};
    use serde_json::json;
    let stamp = "2026-05-12T00:00:00.000Z";
    let frame = |seq: u64, signal: serde_json::Value, link: Option<u64>| -> RuntimeEnvelope {
        serde_json::from_value(
            json!({"version":1,"task_id":"test-task-01","pulse":1,"seq":seq,
        "frame_id":format!("evt:test-task-01:1:{seq}"),"emitted_at":stamp,
        "source":if seq==1{"user_request"}else{"runtime"},"signal":signal,
        "parent_frame_id":link.map(|n|format!("evt:test-task-01:1:{n}"))}),
        )
        .unwrap()
    };
    let call = |n| {
        json!({"type":"tool_call_started","tool_call_id":format!("tx_{n}_0001"),
    "tool_name":"read_file","arguments":{"path":"a"},"status":"pending","started_at":stamp})
    };
    let result = |n| {
        json!({"type":"tool_call_completed","tool_call_id":format!("tx_{n}_0001"),
    "tool_name":"read_file","status":"complete","output":"same","started_at":stamp,"completed_at":stamp,"duration_ms":0})
    };
    let mut frames = [
        frame(1, json!({"type":"pulse_start","input":"read"}), None),
        frame(2, call(1), None),
        frame(3, call(2), None),
        frame(4, result(2), Some(3)),
        frame(5, result(1), Some(2)),
        frame(
            6,
            json!({"type":"validation_result","passed":true,"outputs":[]}),
            None,
        ),
        frame(
            7,
            json!({"type":"approval_request","capability":"read-file","scope":"session"}),
            None,
        ),
        frame(
            8,
            json!({"type":"approval_resolved","capability":"read-file","scope":"session","approved":true}),
            Some(7),
        ),
        frame(
            9,
            json!({"type":"usage_updated","usage":{"input":4,"output":2,"estimated":false}}),
            None,
        ),
        frame(
            10,
            json!({"type":"usage_updated","usage":{"input":5,"output":4,"estimated":false}}),
            None,
        ),
        frame(
            11,
            json!({"type":"pulse_end","status":"completed","changed_files":["a"]}),
            None,
        ),
    ];
    for f in &mut frames[6..8] {
        f.request_id = Some("approval-1".into());
    }
    let mut replay = Replay::new(test_meta());
    for f in &frames[..4] {
        assert!(replay.apply(f).unwrap().is_some());
    }
    let mut restored = replay.clone();
    for f in &frames[4..] {
        assert!(replay.apply(f).unwrap().is_some());
    }
    for f in &frames {
        assert!(replay.apply(f).unwrap().is_none());
    }
    let mut other = frames[3].clone();
    other.emitted_at = "2026-05-12T00:00:00.001Z".into();
    assert!(replay.apply(&other).is_err());
    assert!(restored.apply(&frames[5]).is_err());
    for f in &frames[4..] {
        restored.apply(f).unwrap();
    }
    assert_eq!(replay.document(), restored.document());
    let doc = replay.document();
    assert!(
        doc.completed_turns[0]
            .entries
            .iter()
            .any(|e| matches!(e, PulseEntry::ApprovalResolved { approved: true, .. }))
    );
    assert!(doc.info.active_grants.is_empty());
    let turn = &doc.completed_turns[0];
    assert_eq!(turn.started_at_ms, turn.completed_at_ms);
    assert_eq!((turn.tokens.input, turn.tokens.output), (5, 4));
    assert_eq!(turn.facts.checks, [(true, vec![])]);
    assert_eq!(turn.facts.calls["tx_2_0001"].duration_ms, Some(0));
    assert_eq!(turn.changed_files, ["a"]);
    let ids: Vec<_> = turn
        .entries
        .iter()
        .filter_map(|e| match e {
            PulseEntry::ToolResult { tool_call_id, .. } => Some(tool_call_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["tx_1_0001", "tx_2_0001"]);
}
