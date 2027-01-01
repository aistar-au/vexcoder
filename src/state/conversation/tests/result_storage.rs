//! What happens when output is stored: old text makes room, a short wait for the index is
//! not a loss, and a loss stops requests with the history as it is.
use super::result_pages::{Session, evidence, save};
use super::*;

const MIB: usize = 1024 * 1024;

fn occupied(folder: &Path, task: &str) -> Result<()> {
    let state = crate::runtime::TaskState::state_dir_from(folder);
    std::fs::create_dir_all(&state)?;
    std::fs::write(state.join(format!("{task}.run")), "occupied")?;
    Ok(())
}

#[test]
fn the_oldest_output_that_history_does_not_name_is_removed_first() -> Result<()> {
    let temp = TempDir::new()?;
    let mut session = Session::new(temp.path(), "full", &[]);
    let text = "a".repeat(MIB);
    for n in 0..16 {
        save(&mut session.manager, &n.to_string(), &text, 128);
    }
    session.manager.api_messages.push(ApiMessage {
        role: "user".into(),
        content: Content::Text("[read_file path \"result:1\" shows the retained output]".into()),
        cache_hint: None,
    });
    save(&mut session.manager, "16", &text, 128);
    let dir = evidence(temp.path(), "full");
    assert!(dir.join("1").exists(), "history names it");
    assert!(!dir.join("2").exists(), "the oldest that nothing names");
    assert!(dir.join("17").exists());
    let index: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("index"))?)?;
    assert_eq!(index[1]["kept"], false);
    assert_eq!(index[0]["kept"], true);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn lost_output_stops_requests_and_keeps_history() -> Result<()> {
    let temp = TempDir::new()?;
    let mut session = Session::new(temp.path(), "lost", &[json!({"path":"result:1"})]);
    occupied(temp.path(), "lost")?;
    session.manager.push_user_message("one".into(), None);
    save(&mut session.manager, "must-keep", "needed result", 400);
    session.manager.push_user_message("two".into(), None);

    let error = session.ask().await.expect_err("no request").to_string();
    assert!(error.contains("storage_degraded"), "{error}");
    assert_eq!(session.manager.api_messages.len(), 2);
    assert_eq!(session.manager.compact_with_summary(1, "note"), 0);
    assert_eq!(session.manager.api_messages.len(), 2);
    Ok(())
}

#[test]
fn a_short_wait_for_the_index_lock_does_not_lose_output() -> Result<()> {
    let temp = TempDir::new()?;
    let mut session = Session::new(temp.path(), "busy", &[]);
    save(&mut session.manager, "a", "first", 400);
    let lock = std::fs::File::options()
        .write(true)
        .open(evidence(temp.path(), "busy").join("lock"))?;
    fs2::FileExt::lock_exclusive(&lock)?;
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        drop(lock);
    });
    save(&mut session.manager, "b", "second", 400);
    release.join().expect("the lock was released");
    assert!(evidence(temp.path(), "busy").join("2").exists());
    Ok(())
}

/// A failed save of any result counts, and nothing that cuts history runs afterwards.
#[test]
fn after_a_lost_result_no_path_changes_the_history() -> Result<()> {
    let temp = TempDir::new()?;
    let mut session = Session::new(temp.path(), "cuts", &[]);
    occupied(temp.path(), "cuts")?;
    let manager = &mut session.manager;
    for n in 0..4 {
        manager.push_user_message(format!("question {n}"), None);
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: Content::Blocks(vec![ContentBlock::ToolUse {
                id: format!("call_{n}"),
                name: "search_files".into(),
                input: json!({}),
                metadata: None,
            }]),
            cache_hint: None,
        });
        manager.api_messages.push(ApiMessage {
            role: "user".into(),
            content: Content::Blocks(vec![ContentBlock::ToolResult {
                tool_use_id: format!("call_{n}"),
                content: "a line\n".repeat(400),
                is_error: false,
            }]),
            cache_hint: None,
        });
    }
    let mut round = crate::state::conversation::results::RoundResults::new(true, 400);
    let read = Ok("text".to_string());
    manager.add_result("r".into(), "read_file", &json!({}), &read, None, &mut round);
    let before = serde_json::to_string(&manager.api_messages)?;

    manager.prune_message_history(2);
    assert_eq!(manager.prune_retry_history(2, 9, 9, "task"), 9);
    assert_eq!(manager.prune_message_history_preserving(2, 9), 9);
    manager.compact_for_context_overflow();
    assert_eq!(manager.compact_with_summary(1, "note"), 0);
    manager.condense_old_tool_results(1);
    assert_eq!(serde_json::to_string(&manager.api_messages)?, before);
    let refused = manager.admit_request(9, 0).err().expect("no request");
    assert!(refused.to_string().contains("storage_degraded"));
    assert_eq!(serde_json::to_string(&manager.api_messages)?, before);
    Ok(())
}
