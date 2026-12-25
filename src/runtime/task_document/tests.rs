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

/// Resume reads the saved record, and that names the files by the `path` of a call.
#[test]
fn a_patched_file_is_in_the_record_after_save_and_resume() {
    use crate::runtime::RuntimeSignal;
    use crate::runtime::task_state::TaskState;
    use crate::state::ToolStatus;
    let id = uuid::Uuid::new_v4().to_string();
    let condenser = TaskDocumentCondenser::new();
    let info = TaskInfo {
        id: id.clone(),
        ..test_meta()
    };
    let mut doc = condenser.begin_task(info);
    condenser.begin_turn(&mut doc, "patch it".into(), 2000, PulseToolPolicy::Default);
    let time = "2026-12-25T00:00:00Z".to_string();
    for (call, path, fits) in [("tx_1", "src/a.rs", true), ("tx_2", "src/b.rs", false)] {
        let patch = "@@ -1 +1 @@\n-a\n+b\n";
        let start = RuntimeSignal::ToolCallStarted {
            tool_call_id: call.into(),
            tool_name: "apply_patch".into(),
            arguments: serde_json::json!({"path": path, "patch": patch}),
            status: ToolStatus::Executing,
            started_at: time.clone(),
        };
        let (evidence, tool_call_id) = (None, call.to_string());
        let (tool_name, completed_at) = (Some("apply_patch".to_string()), time.clone());
        let end = if fits {
            RuntimeSignal::ToolCallCompleted {
                evidence,
                tool_call_id,
                tool_name,
                status: ToolStatus::Complete,
                started_at: None,
                completed_at,
                duration_ms: None,
                output: "Applied patch".into(),
            }
        } else {
            RuntimeSignal::ToolCallFailed {
                evidence,
                tool_call_id,
                tool_name,
                status: ToolStatus::Error,
                started_at: None,
                completed_at,
                duration_ms: None,
                output: "Hunk 1 does not fit".into(),
            }
        };
        condenser.apply_runtime_signal(&mut doc, start);
        condenser.apply_runtime_signal(&mut doc, end);
    }
    condenser.finish_turn(
        &mut doc,
        PulseOutcome::Completed,
        PulseTokens::default(),
        3000,
    );

    let dir = tempfile::TempDir::new().unwrap();
    condenser
        .persistable_snapshot(&doc)
        .save(dir.path())
        .unwrap();
    let resumed = condenser.restore_from_snapshot(TaskState::load(dir.path(), &id).unwrap());
    assert_eq!(resumed.info.id, id);
    assert_eq!(resumed.completed_turns[0].changed_files, ["src/a.rs"]);
}
