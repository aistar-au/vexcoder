use super::{reading::Reader, *};
use crate::state::conversation::results::RoundResults;

fn save(reader: &mut Reader, id: &str, text: &str) {
    reader.manager.add_result(
        id.into(),
        "search_files",
        &json!({}),
        &Ok(text.into()),
        None,
        &mut RoundResults::new(true, 128),
    );
}

async fn page(manager: &ConversationManager, n: u64) -> Result<String> {
    manager
        .execute_tool_with_timeout_with_updates(
            "read_file",
            &json!({"path":format!("result:{n}"),"offset":2,"limit":1}),
            Duration::from_secs(5),
            None,
        )
        .await
}

#[tokio::test]
async fn plan_08_budget_restart_finds_evicted_text_and_reports_expiry() {
    let mut r = Reader::new("a.rs", "original");
    r.manager.bind_task("resume", None);
    save(&mut r, "start", "one\ntwo\nthree");
    for n in 0..5 {
        save(&mut r, &n.to_string(), &"a".repeat(1024 * 1024));
    }
    let view = page(&r.manager, 1).await.unwrap();
    assert_eq!(view, "(showing lines 2-2 of 3, next offset 3)\ntwo");
    r.manager.clear_messages();
    r.manager.bind_task("other", None);
    assert!(
        page(&r.manager, 1)
            .await
            .unwrap_err()
            .to_string()
            .contains("result_unknown")
    );
    r.manager.bind_task("resume", None);
    assert_eq!(page(&r.manager, 1).await.unwrap(), view);
    let state = crate::runtime::TaskState::state_dir_from(r.dir.path());
    std::fs::remove_file(state.join("resume.run/evidence/1")).unwrap();
    assert!(
        page(&r.manager, 1)
            .await
            .unwrap_err()
            .to_string()
            .contains("result_expired")
    );
}

#[test]
fn plan_08_budget_storage_failure_preserves_history() {
    let mut r = Reader::new("a.rs", "original");
    r.manager.bind_task("full", None);
    let state = crate::runtime::TaskState::state_dir_from(r.dir.path());
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("full.run"), "occupied").unwrap();
    r.ask(10);
    save(&mut r, "must-keep", "needed result");
    r.ask(20);
    assert_eq!(r.manager.compact_with_summary(1, "note"), 0);
    let failure = r
        .manager
        .admit_request(1, 0)
        .err()
        .expect("report degraded storage");
    assert!(failure.to_string().contains("storage_degraded"));
    assert_eq!(r.manager.api_messages.len(), 2);
}
