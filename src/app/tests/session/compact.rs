use super::*;
use crate::runtime::{
    AssistantBlockEntry, AssistantPhase, PulseEntry, PulseOutcome, TurnDocument, WorkingSetRecord,
};

#[test]
fn compact_resets_transcript_with_boundary_marker() {
    let state_dir = crate::test_support::lasting_dir();
    let _env = crate::test_support::TempEnv::set("VEX_STATE_DIR", state_dir.path());
    let mut mode = TuiMode::new();
    mode.push_history_line("stale transcript".to_string());
    let mut ctx = setup_ctx();
    mode.on_user_input("/compact".to_string(), &mut ctx);
    assert!(
        mode.history_lines()[0].starts_with("[compacted: "),
        "expected compacted marker, got: {}",
        mode.history_lines()[0]
    );
    assert!(!mode.is_pulse_in_progress());
}

#[test]
fn compact_preserves_task_id_and_grants() {
    let state_dir = crate::test_support::lasting_dir();
    let _env = crate::test_support::TempEnv::set("VEX_STATE_DIR", state_dir.path());
    let mut mode = TuiMode::new();
    let original_id = mode.current_task_id();
    mode.task_doc.info.active_grants.insert(
        crate::runtime::Capability::Network,
        crate::runtime::ApprovalScope::Session,
    );
    let mut ctx = setup_ctx();
    mode.on_user_input("/compact".to_string(), &mut ctx);
    assert_eq!(mode.current_task_id(), original_id);
    assert_eq!(
        mode.task_doc
            .info
            .active_grants
            .get(&crate::runtime::Capability::Network),
        Some(&crate::runtime::ApprovalScope::Session)
    );
    assert!(mode.active_edit_loop.is_none());
}

pub(super) fn completed_turn(input: &str, response: &str, changed_file: &str) -> TurnDocument {
    TurnDocument {
        facts: Default::default(),
        turn_index: 0,
        input: input.to_string(),
        entries: vec![
            PulseEntry::UserInput {
                step_id: 1,
                text: input.to_string(),
            },
            PulseEntry::AssistantBlock {
                step_id: 2,
                block: AssistantBlockEntry {
                    block_index: 0,
                    phase: AssistantPhase::Final,
                    content: response.to_string(),
                    collapsed: false,
                    streaming: false,
                },
            },
        ],
        outcome: PulseOutcome::Completed,
        changed_files: vec![changed_file.to_string()],
        command_history: Vec::new(),
        tokens: crate::usage::PulseTokens::default(),
        started_at_ms: 1,
        completed_at_ms: 2,
        ttft_ms: None,
        timings: None,
    }
}

#[test]
fn compact_writes_working_set_before_clearing_pulses() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let temp = crate::test_support::lasting_dir();
    crate::test_support::test_set_var(&_env_lock, "VEX_STATE_DIR", temp.path().as_os_str());

    let mut mode = TuiMode::new();
    let task_id = mode.current_task_id();
    mode.task_doc.completed_turns.push(completed_turn(
        "distinctive compact objective",
        "verified compact result",
        "src/runtime/task_state/working_set.rs",
    ));
    let mut ctx = setup_ctx();
    mode.on_user_input("/compact".to_string(), &mut ctx);

    assert!(
        mode.task_doc.completed_turns.is_empty(),
        "compact must clear completed pulses after writing the record"
    );
    let loaded = WorkingSetRecord::load(temp.path(), &task_id).expect("working-set sidecar");
    assert_eq!(loaded.objective, "distinctive compact objective");
    assert!(
        loaded.changed_paths.iter().any(|change| change
            .path
            .ends_with("src/runtime/task_state/working_set.rs")),
        "record must copy changed_files from pulses that compact later clears; got {:?}",
        loaded.changed_paths
    );
    assert!(
        loaded
            .verified_results
            .iter()
            .any(|result| result.contains("verified compact result")),
        "record must copy assistant final text from pulses; got {:?}",
        loaded.verified_results
    );
    let prompt = ctx
        .test_system_prompt_try_lock()
        .expect("conversation lock");
    assert!(
        prompt.contains("distinctive compact objective"),
        "next request system prompt must contain WorkingSetRecord::as_prompt_block; got {prompt}"
    );
    assert!(prompt.contains("[working-set record: start]"));
    assert_eq!(mode.current_task_id(), task_id);

    crate::test_support::test_remove_var(&_env_lock, "VEX_STATE_DIR");
}

#[test]
fn compact_retains_objective_across_later_writes() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let temp = crate::test_support::lasting_dir();
    crate::test_support::test_set_var(&_env_lock, "VEX_STATE_DIR", temp.path().as_os_str());

    let mut mode = TuiMode::new();
    let task_id = mode.current_task_id();
    mode.task_doc.completed_turns.push(completed_turn(
        "original durable objective",
        "first window result",
        "src/app/pulse.rs",
    ));
    let mut ctx = setup_ctx();
    mode.on_user_input("/compact".to_string(), &mut ctx);
    assert!(mode.task_doc.completed_turns.is_empty());

    mode.task_doc.completed_turns.push(completed_turn(
        "post-compact unrelated input",
        "second window result",
        "src/app/commands/session.rs",
    ));
    mode.on_user_input("/compact".to_string(), &mut ctx);

    let loaded = WorkingSetRecord::load(temp.path(), &task_id).expect("working-set sidecar");
    assert_eq!(
        loaded.objective, "original durable objective",
        "objective is write-once; later compact windows must not overwrite it"
    );
    assert_eq!(loaded.next_action, "post-compact unrelated input");
    assert!(
        loaded
            .verified_results
            .iter()
            .any(|result| result.contains("second window result")),
        "episodic verified_results still come from the current window; got {:?}",
        loaded.verified_results
    );
    assert!(
        loaded
            .changed_paths
            .iter()
            .any(|change| change.path.ends_with("src/app/commands/session.rs")),
        "episodic changed_paths still come from the current window; got {:?}",
        loaded.changed_paths
    );
    let prompt = ctx
        .test_system_prompt_try_lock()
        .expect("conversation lock");
    assert!(prompt.contains("original durable objective"));
    assert!(prompt.contains("post-compact unrelated input"));

    crate::test_support::test_remove_var(&_env_lock, "VEX_STATE_DIR");
}

#[test]
fn compact_keeps_completed_turns_when_working_set_write_fails() {
    use crate::runtime::task_state::working_set_path;

    let state_dir = crate::test_support::lasting_dir();
    let _env = crate::test_support::TempEnv::set("VEX_STATE_DIR", state_dir.path());
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    let task_id = mode.current_task_id();
    let sidecar = working_set_path(state_dir.path(), &task_id);
    let temp_sidecar = sidecar.with_file_name(format!(
        "{}.tmp",
        sidecar.file_name().unwrap().to_str().unwrap()
    ));

    let prior = WorkingSetRecord::new("prior objective");
    prior.save(state_dir.path(), &task_id).unwrap();
    let prior_bytes = std::fs::read(&sidecar).unwrap();
    ctx.seed_from_working_set(prior);
    let prompt = ctx.test_system_prompt_try_lock().unwrap();
    ctx.test_record_session_pulse(crate::usage::PulseTokens {
        input: 12,
        output: 7,
        ..Default::default()
    });
    let tokens = ctx.session_tokens_rollup();

    mode.task_doc.completed_turns.push(completed_turn(
        "current objective",
        "current result",
        "src/app/pulse.rs",
    ));
    mode.persist_task_document();
    let saved_before = TaskState::load(state_dir.path(), &task_id).unwrap();
    assert_eq!(saved_before.pulses.len(), 1);

    std::fs::create_dir(&temp_sidecar).unwrap();
    mode.on_user_input("/compact".into(), &mut ctx);

    assert_eq!(mode.task_doc.completed_turns.len(), 1);
    assert!(mode.task_doc.context_compaction.is_empty());
    assert_eq!(
        TaskState::load(state_dir.path(), &task_id).unwrap(),
        saved_before
    );
    assert_eq!(std::fs::read(&sidecar).unwrap(), prior_bytes);
    assert_eq!(ctx.test_system_prompt_try_lock().unwrap(), prompt);
    assert_eq!(ctx.session_tokens_rollup(), tokens);
    let history = mode.history_lines();
    assert!(
        history
            .iter()
            .any(|line| line.contains("working-set save failed"))
    );
    assert!(!history.iter().any(|line| line.starts_with("[compacted:")));

    std::fs::remove_dir(&temp_sidecar).unwrap();
    mode.on_user_input("/compact".into(), &mut ctx);

    assert!(mode.task_doc.completed_turns.is_empty());
    assert_eq!(mode.task_doc.context_compaction.len(), 1);
    let saved_after = TaskState::load(state_dir.path(), &task_id).unwrap();
    assert!(saved_after.pulses.is_empty());
    assert_eq!(saved_after.context_compaction.len(), 1);
    assert!(
        ctx.test_system_prompt_try_lock()
            .unwrap()
            .contains("current result")
    );
}
