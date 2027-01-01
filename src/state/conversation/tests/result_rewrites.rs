//! Every change of the history is named in the receipt of the next request, with its reason,
//! its sources by number and the digests before and after.
use super::result_pages::save;
use super::result_provenance::{reply, results_of};
use super::*;
use crate::runtime::ModelProtocol;
use crate::runtime::task_state::{StateEnvelope, TaskState, evidence::digest};
use crate::state::conversation::results::RoundResults;
use axum::{Router, http::StatusCode, routing::post};

/// A local server that first refuses this many requests as too long, and then answers.
async fn session(
    folder: &Path,
    refusals: usize,
) -> Result<(ConversationManager, tokio::task::JoinHandle<()>)> {
    let path = "/v1/chat/completions";
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let route = post(move || async move {
        let header = [("content-type", "text/event-stream")];
        if count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < refusals {
            let body = "context length exceeded".to_string();
            return (StatusCode::BAD_REQUEST, header, body);
        }
        (
            StatusCode::OK,
            header,
            reply(ModelProtocol::ChatCompat, false),
        )
    });
    let router = Router::new().route(path, route);
    let (server, address) = crate::test_support::spawn_axum_server(router).await;
    let mut config = crate::config::Config::default_for_tui();
    config.model_url = format!("http://{address}{path}");
    config.model_protocol = ModelProtocol::ChatCompat;
    config.model_token = None;
    let state = TaskState::state_dir_from(folder);
    TaskState::new("cut".into()).save(&state)?;
    let operator = ToolOperator::new(folder.into());
    let mut manager = ConversationManager::new(ApiClient::new(&config)?, operator);
    manager.bind_task("cut", None);
    Ok((manager, server))
}

/// One long result under the number 1, and this many turns after it.
fn search_then_talk(manager: &mut ConversationManager, turns: usize) {
    let long = "a line\n".repeat(200);
    save(manager, "old", &long, 400);
    manager.push_user_message("Search".into(), None);
    manager.api_messages.push(ApiMessage {
        role: "assistant".into(),
        content: Content::Blocks(vec![ContentBlock::ToolUse {
            id: "old".into(),
            name: "search_files".into(),
            input: json!({}),
            metadata: None,
        }]),
        cache_hint: None,
    });
    manager.api_messages.push(ApiMessage {
        role: "user".into(),
        content: Content::Blocks(vec![ContentBlock::ToolResult {
            tool_use_id: "old".into(),
            content: long,
            is_error: false,
        }]),
        cache_hint: None,
    });
    for turn in 0..turns {
        manager.push_user_message(format!("question {turn}"), None);
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: Content::Text("answer".into()),
            cache_hint: None,
        });
    }
}

fn receipts(folder: &Path) -> Result<Vec<serde_json::Value>> {
    let state = TaskState::state_dir_from(folder);
    let saved = serde_json::to_value(StateEnvelope::load_for_task(&state, "cut")?)?;
    Ok(saved["deliveries"].as_array().expect("receipts").clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_result_that_is_shortened_and_removed_is_named_each_time() -> Result<()> {
    let temp = TempDir::new()?;
    let (mut manager, server) = session(temp.path(), 0).await?;
    search_then_talk(&mut manager, 12);
    manager.send_message("Go on".into(), None).await?;
    server.abort();

    // Shortened first and then removed. Both times it is named, and the digests follow each other.
    let deliveries = receipts(temp.path())?;
    let first = &deliveries[0]["rewrites"];
    for cut in [&first[0], &first[1]] {
        assert_eq!(cut["cause"], "budget_prune", "{deliveries:?}");
        assert_eq!(cut["sources"], json!([1]), "{deliveries:?}");
    }
    assert_eq!(first[0]["after"], first[1]["before"]);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_retry_after_a_refused_prompt_names_what_it_dropped() -> Result<()> {
    let temp = TempDir::new()?;
    let (mut manager, server) = session(temp.path(), 1).await?;
    search_then_talk(&mut manager, 1);
    manager.send_message("Go on".into(), None).await?;
    server.abort();

    // The refused request left no receipt. The one that was answered says what changed.
    let deliveries = receipts(temp.path())?;
    assert_eq!(deliveries.len(), 1, "{deliveries:?}");
    let cuts = deliveries[0]["rewrites"].as_array().expect("cuts");
    assert!(
        cuts.iter().any(|cut| cut["sources"] == json!([1])),
        "{deliveries:?}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_compaction_names_the_results_that_it_replaced() -> Result<()> {
    let temp = TempDir::new()?;
    let (mut manager, server) = session(temp.path(), 0).await?;
    search_then_talk(&mut manager, 3);
    assert!(manager.compact_with_summary(1, "note") > 0);
    manager.send_message("Go on".into(), None).await?;
    server.abort();

    let deliveries = receipts(temp.path())?;
    let cut = &deliveries[0]["rewrites"][0];
    assert_eq!(cut["cause"], "compaction", "{deliveries:?}");
    assert_eq!(cut["sources"], json!([1]), "{deliveries:?}");
    Ok(())
}

/// A local server of one protocol that answers, and what it was sent.
pub(super) async fn answering(
    protocol: ModelProtocol,
    folder: &Path,
) -> Result<(
    ConversationManager,
    mpsc::UnboundedReceiver<serde_json::Value>,
    tokio::task::JoinHandle<()>,
)> {
    let path = if protocol == ModelProtocol::ChatCompat {
        "/v1/chat/completions"
    } else {
        "/v1/messages"
    };
    let (sent, received) = mpsc::unbounded_channel();
    let route = post(
        move |axum::Json(request): axum::Json<serde_json::Value>| async move {
            sent.send(request).unwrap();
            let header = [("content-type", "text/event-stream")];
            (header, reply(protocol, false))
        },
    );
    let router = Router::new().route(path, route);
    let (server, address) = crate::test_support::spawn_axum_server(router).await;
    let mut config = crate::config::Config::default_for_tui();
    config.model_url = format!("http://{address}{path}");
    config.model_protocol = protocol;
    config.model_token = None;
    let state = TaskState::state_dir_from(folder);
    TaskState::new("cut".into()).save(&state)?;
    let operator = ToolOperator::new(folder.into());
    let mut manager = ConversationManager::new(ApiClient::new(&config)?, operator);
    manager.bind_task("cut", None);
    Ok((manager, received, server))
}

pub(super) fn pair(
    manager: &mut ConversationManager,
    id: &str,
    name: &str,
    text: &str,
    failed: bool,
) {
    manager.api_messages.push(ApiMessage {
        role: "assistant".into(),
        content: Content::Blocks(vec![ContentBlock::ToolUse {
            id: id.into(),
            name: name.into(),
            input: json!({}),
            metadata: None,
        }]),
        cache_hint: None,
    });
    manager.api_messages.push(ApiMessage {
        role: "user".into(),
        content: Content::Blocks(vec![ContentBlock::ToolResult {
            tool_use_id: id.into(),
            content: text.into(),
            is_error: failed,
        }]),
        cache_hint: None,
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn moved_feedback_keeps_its_source_carrier_and_reason_on_both_apis() -> Result<()> {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let temp = TempDir::new()?;
        let (mut manager, mut received, server) = answering(protocol, temp.path()).await?;
        manager.push_user_message("Rename it".into(), None);
        let mut round = RoundResults::new(true, 400);
        let found = Ok("found it".to_string());
        manager.add_result(
            "read".into(),
            "search_files",
            &json!({}),
            &found,
            None,
            &mut round,
        );
        manager.refuse_call(
            &mut round,
            "edit".into(),
            "apply_patch",
            &json!({}),
            "refused",
        );
        pair(&mut manager, "read", "search_files", "found it", false);
        pair(&mut manager, "edit", "apply_patch", "refused", true);
        manager
            .ledger
            .refused_renames
            .insert("edit".into(), "Line 1 is not renamed.".into());
        assert!(manager.cut_refused_renames(0));
        manager.send_message("Go on".into(), None).await?;
        manager.send_message("And again".into(), None).await?;
        server.abort();

        let state = TaskState::state_dir_from(temp.path());
        let saved = serde_json::to_value(StateEnvelope::load_for_task(&state, "cut")?)?;
        // The source keeps its tool and the digest of what it said.
        let source = &saved["results"][1];
        assert_eq!(source["tool"], "apply_patch", "{saved}");
        assert_eq!(source["call_id"], "edit");
        assert_eq!(source["sha256"], digest("refused"));
        let rewrite = &saved["deliveries"][0]["rewrites"][0];
        assert_eq!(rewrite["cause"], "refused_rename");
        assert_eq!(rewrite["sources"], json!([2]));
        assert_ne!(rewrite["before"], rewrite["after"]);
        // Both requests carry it on the result of the search.
        for n in 0..2 {
            let request = received.try_recv()?;
            let sent = results_of(&request);
            assert_eq!(sent.len(), 1, "{protocol:?} {sent:?}");
            assert!(sent[0].1.contains("Line 1 is not renamed."), "{sent:?}");
            let shown = saved["deliveries"][n]["results"]
                .as_array()
                .expect("linked");
            assert_eq!(shown.len(), 1, "{protocol:?} {shown:?}");
            assert_eq!(shown[0]["number"], 1);
            assert_eq!(shown[0]["feedback_sources"], json!([2]));
            assert_eq!(shown[0]["sha256"], digest(&sent[0].1));
        }
    }
    Ok(())
}
