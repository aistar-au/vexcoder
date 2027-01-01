use super::*;
use crate::runtime::{PulseOutcome, WorkingSetRecord, task_state::working_set_path};

#[test]
fn plan_09_restart_reports_one_failed_save_without_rewriting_the_outcome() {
    let state = crate::test_support::lasting_dir();
    let _env = crate::test_support::TempEnv::set("VEX_STATE_DIR", state.path());
    let ctx = setup_ctx();
    let mut mode = TuiMode::new();
    let task = mode.current_task_id();
    let sidecar = working_set_path(state.path(), &task);
    WorkingSetRecord::new("prior objective")
        .save(state.path(), &task)
        .unwrap();
    let previous = std::fs::read(&sidecar).unwrap();
    let block = sidecar.with_extension("json.tmp");
    std::fs::create_dir(&block).unwrap();
    mode.begin_turn_capture("check the change".into());
    mode.commit_completed_turn(&ctx);
    assert_eq!(
        mode.task_doc.completed_turns[0].outcome,
        PulseOutcome::Completed
    );
    assert_eq!(std::fs::read(&sidecar).unwrap(), previous);
    let warnings = |mode: &TuiMode| {
        mode.pre_session_notices
            .iter()
            .filter(|text| text.contains("working set") && text.contains("resume"))
            .count()
    };
    assert_eq!(warnings(&mode), 1);
    std::fs::remove_dir(block).unwrap();
    mode.begin_turn_capture("continue the task".into());
    mode.commit_completed_turn(&ctx);
    assert_eq!(mode.task_doc.completed_turns.len(), 2);
    assert_ne!(std::fs::read(sidecar).unwrap(), previous);
    assert_eq!(warnings(&mode), 1);
}
