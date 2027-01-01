//! `/compact` and `/resume` after a read left the prompt in place (issue 502).
use super::compact::completed_turn;
use super::*;
use crate::runtime::WorkingSetRecord;
use crate::runtime::task_state::working_set_path;

#[test]
fn compact_and_resume_keep_the_record_after_a_read_was_cleared() {
    let state_dir = crate::test_support::lasting_dir();
    let state_dir = state_dir.path();
    let _env = crate::test_support::TempEnv::set("VEX_STATE_DIR", state_dir);
    let mut mode = TuiMode::new();
    let task_id = mode.current_task_id();
    let turn = completed_turn("current objective", "current result", "src/a.rs");
    mode.task_doc.completed_turns.push(turn);
    mode.persist_task_document();
    let record = WorkingSetRecord::new("prior objective");
    record.save(state_dir, &task_id).unwrap();
    let sidecar = working_set_path(state_dir, &task_id);
    let saved = || {
        let task = std::fs::read(state_dir.join(format!("{task_id}.json"))).unwrap();
        (task, std::fs::read(&sidecar).unwrap())
    };
    let before = saved();

    let (conversation, _files) = ConversationManager::test_with_cleared_read();
    let (tx, _rx) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(conversation, tx, CancellationToken::new());
    let messages = ctx.test_message_count_try_lock();
    assert!(messages > Some(0));
    assert!(saved() == before, "clearing writes nothing");

    // The record cannot be written, so nothing may be given up for it.
    let name = sidecar.file_name().unwrap().to_str().unwrap();
    let blocked = sidecar.with_file_name(format!("{name}.tmp"));
    std::fs::create_dir(&blocked).unwrap();
    mode.on_user_input("/compact".into(), &mut ctx);
    assert_eq!(mode.task_doc.completed_turns.len(), 1);
    assert!(mode.task_doc.context_compaction.is_empty());
    assert_eq!(ctx.test_message_count_try_lock(), messages);
    assert!(saved() == before, "a refused /compact writes nothing");

    let mut later = TuiMode::new();
    later.on_user_input(format!("/resume {task_id}"), &mut ctx);
    assert_eq!(later.current_task_id(), task_id);
    let prompt = ctx.test_system_prompt_try_lock().unwrap();
    assert!(prompt.contains(&record.as_prompt_block()), "{prompt}");
    assert_eq!(ctx.test_message_count_try_lock(), Some(0));
    assert_eq!(saved().1, before.1);
}
