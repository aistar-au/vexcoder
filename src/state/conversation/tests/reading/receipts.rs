use super::*;

#[tokio::test]
async fn result_receipts_identify_the_actual_request_after_reopen() {
    use crate::runtime::{
        ModelProtocol,
        task_state::{StateEnvelope, TaskState},
    };
    use axum::{Json, Router, http::HeaderMap, routing::post};
    use sha2::{Digest, Sha256};
    let digest = |s: &str| format!("{:x}", Sha256::digest(s));
    for (path, protocol) in [
        ("/v1/messages", ModelProtocol::MessagesV1),
        ("/v1/chat/completions", ModelProtocol::ChatCompat),
    ] {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let route = post(
            move |headers: HeaderMap, Json(payload): Json<serde_json::Value>| async move {
                tx.send((
                    headers["x-request-id"].to_str().unwrap().to_owned(),
                    payload,
                ))
                .unwrap();
                (
                    [("content-type", "text/event-stream")],
                    if path.ends_with("messages") {
                        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n"
                    } else {
                        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
                    },
                )
            },
        );
        let (server, addr) =
            crate::test_support::spawn_axum_server(Router::new().route(path, route)).await;
        let mut config = crate::config::Config::default_for_tui();
        config.model_url = format!("http://{addr}{path}");
        config.model_protocol = protocol;
        config.model_token = None;
        let mut reader = Reader::new("a.rs", "private source\n");
        let task = "receipt-test";
        let dir = TaskState::state_dir_from(reader.dir.path());
        TaskState::new(task.into()).save(&dir).unwrap();
        reader.manager.bind_task(task, None);
        reader.ask(1);
        let local = reader.read(1, 1);
        let mut m = reader.manager;
        m.provider_ids.insert(local.clone(), "remote-key".into());
        m.client = Arc::new(ApiClient::new(&config).unwrap());
        m.send_message("continue".into(), None).await.unwrap();
        let (id, q) = rx.recv().await.unwrap();
        server.abort();
        drop(m);
        let seen = if path.ends_with("messages") {
            &q["messages"][2]["content"][0]["content"]
        } else {
            &q["messages"][3]["content"]
        };
        let text = seen.as_str().unwrap();
        assert!(text.contains("private source"));
        let state =
            serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
        assert_eq!(state["results"][0]["call_id"], local);
        let receipt = &state["deliveries"][0];
        assert_eq!(receipt["request_id"], id);
        let shown = &receipt["results"][0];
        assert_eq!(shown["number"], 1);
        assert_eq!(shown["sha256"], digest(text));
        assert_eq!(shown["provider_sha256"], digest("remote-key"));
        assert!(!state.to_string().contains("private source"));
        assert!(!state.to_string().contains("remote-key"));
    }
}

// #571 evidence continuity. A reader of the saved index must be able to tell
// "sent without a link" and "not recorded" apart from "not sent".
#[test]
fn request_receipts_report_unlinked_results_and_missed_saves() {
    use crate::runtime::task_state::{StateEnvelope, TaskState};
    let mut reader = Reader::new("a.rs", "one\n");
    let task = "gap-test";
    let dir = TaskState::state_dir_from(reader.dir.path());
    TaskState::new(task.into()).save(&dir).unwrap();
    reader.manager.bind_task(task, None);
    reader.ask(1);
    reader.read(1, 1);
    let mut m = reader.manager;
    let text = |role: &str, text: &str| crate::types::ApiMessage {
        role: role.into(),
        content: crate::types::Content::Text(text.into()),
        cache_hint: None,
    };
    m.api_messages
        .push(text("user", "tool_result search_files:\na.rs:1: one"));
    m.api_messages
        .push(text("user", "Why does tool_result appear here?"));
    let send = |m: &mut ConversationManager, id: &str| {
        let request = m.messages_for_api();
        let stamp = crate::api::client::RequestStamp {
            id: id.into(),
            protocol: "messages",
            context_sha256: String::new(),
        };
        m.record_delivery(stamp, &request);
    };
    let lock = fs::File::options()
        .write(true)
        .open(dir.join("gap-test.run/evidence/lock"))
        .unwrap();
    fs2::FileExt::lock_exclusive(&lock).unwrap();
    for i in 0..64 {
        send(&mut m, &format!("lost {i}"));
    }
    fs2::FileExt::unlock(&lock).unwrap();
    send(&mut m, "first");
    send(&mut m, "second");
    drop(m);
    let state = serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
    let sent = state["deliveries"].as_array().unwrap();
    // 65 receipts waited for the lock and 64 of them fit.
    assert_eq!(sent.len(), 65);
    assert_eq!(sent[0]["request_id"], "lost 1");
    assert_eq!(sent[0]["missed_before"], 1);
    assert_eq!(sent[0]["results"].as_array().unwrap().len(), 1);
    assert_eq!(sent[0]["unlinked_results"], 1);
    assert_eq!(sent[63]["request_id"], "first");
    assert!(sent[64].get("missed_before").is_none(), "{}", sent[64]);
}

// #571 evidence continuity. A continued task adds to its index, and a reused
// call ID must never point a receipt at the result of an earlier call.
#[test]
fn request_receipts_continue_after_reopen_without_a_false_link() {
    use crate::runtime::task_state::{StateEnvelope, TaskState};
    let task = "continued";
    let mut reader = Reader::new("a.rs", "one\ntwo\n");
    let dir = TaskState::state_dir_from(reader.dir.path());
    TaskState::new(task.into()).save(&dir).unwrap();
    let send = |m: &mut ConversationManager, id: &str| {
        let request = m.messages_for_api();
        let stamp = crate::api::client::RequestStamp {
            id: id.into(),
            protocol: "messages",
            context_sha256: String::new(),
        };
        m.record_delivery(stamp, &request);
    };
    reader.manager.bind_task(task, None);
    reader.ask(1);
    send(&mut reader.manager, "before");
    reader.read(1, 1);
    send(&mut reader.manager, "after");

    let mut m = reader.manager;
    m.api_messages.clear();
    m.results = Default::default();
    send(&mut m, "reopened");
    let input = serde_json::json!({"path": "a.rs"});
    let save = |m: &mut ConversationManager, text: &str| {
        m.results
            .save(&dir, task, "reused", "search_files", &input, text)
    };
    save(&mut m, "first").unwrap();
    assert_eq!(m.results.numbers["reused"], 2);

    let lock = fs::File::options()
        .write(true)
        .open(dir.join("continued.run/evidence/lock"))
        .unwrap();
    fs2::FileExt::lock_exclusive(&lock).unwrap();
    assert!(save(&mut m, "second").is_err());
    fs2::FileExt::unlock(&lock).unwrap();
    assert!(!m.results.numbers.contains_key("reused"));

    let state = serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
    let ids: Vec<_> = state["deliveries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["request_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["before", "after", "reopened"]);
    assert_eq!(state["results"][0]["produced_by"], "before");
    assert_eq!(state["results"][1]["produced_by"], "reopened");
}
