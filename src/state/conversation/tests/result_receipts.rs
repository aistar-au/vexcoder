//! What a receipt cannot name is counted in it, and a receipt that cannot be written waits.
use super::result_pages::{Session, save};
use super::result_rewrites::{answering, pair};
use super::*;
use crate::runtime::ModelProtocol;
use crate::runtime::task_state::{StateEnvelope, TaskState};
use crate::state::conversation::prompt_log::RewriteCause;

/// Only the newest changes wait for a receipt, and a receipt says how many it lost.
#[test]
fn a_receipt_counts_the_changes_and_sources_that_it_cannot_name() -> Result<()> {
    let temp = TempDir::new()?;
    let mut session = Session::new(temp.path(), "many", &[]);
    let manager = &mut session.manager;
    let state = TaskState::state_dir_from(temp.path());
    TaskState::new("many".into()).save(&state)?;
    save(manager, "kept", "text", 400);
    // A result that was never numbered, and then 70 changes.
    pair(manager, "unnumbered", "search_files", "text", false);
    for n in 0..70 {
        manager.noted_cut(RewriteCause::BudgetPrune, |this| {
            if n == 69 {
                this.api_messages.clear();
            } else {
                this.push_user_message(format!("note {n}"), None);
            }
        });
    }
    let request = manager.messages_for_api();
    let stamp = crate::api::client::RequestStamp {
        id: "after".into(),
        protocol: "messages",
        context_sha256: String::new(),
    };
    manager.record_delivery(stamp, &request);

    let saved = serde_json::to_value(StateEnvelope::load_for_task(&state, "many")?)?;
    let receipt = &saved["deliveries"][0];
    assert_eq!(receipt["omitted_rewrites"], 6, "{receipt}");
    let rewrites = receipt["rewrites"].as_array().expect("changes");
    assert_eq!(rewrites.len(), 64);
    assert_eq!(rewrites[63]["unnumbered_sources"], 1, "{}", rewrites[63]);
    Ok(())
}

/// A receipt that cannot be written holds no request back. It is written with a later one.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_receipt_waits_and_requests_go_on() -> Result<()> {
    let temp = TempDir::new()?;
    let (mut manager, mut received, server) =
        answering(ModelProtocol::ChatCompat, temp.path()).await?;
    save(&mut manager, "kept", "text", 400);
    let evidence = super::result_pages::evidence(temp.path(), "cut");
    // The index of receipts cannot be read or written. Results are not affected.
    std::fs::create_dir(evidence.join("requests"))?;
    manager.send_message("Go on".into(), None).await?;
    manager.send_message("And again".into(), None).await?;
    assert!(manager.all_output_kept().is_ok());
    std::fs::remove_dir(evidence.join("requests"))?;
    manager.send_message("Once more".into(), None).await?;
    server.abort();

    let state = TaskState::state_dir_from(temp.path());
    let saved = serde_json::to_value(StateEnvelope::load_for_task(&state, "cut")?)?;
    let mut requests = 0;
    while received.try_recv().is_ok() {
        requests += 1;
    }
    assert_eq!(requests, 3);
    assert_eq!(
        saved["deliveries"].as_array().map(Vec::len),
        Some(3),
        "{saved}"
    );
    Ok(())
}
