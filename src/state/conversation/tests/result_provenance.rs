//! Every result that a request carries is linked to its number, also a refusal and text that a
//! rewrite moved, across pulses, a restart and a provider ID that comes back.
use super::*;
use crate::runtime::ModelProtocol;
use crate::runtime::TaskDocumentCondenser;
use crate::runtime::task_state::{StateEnvelope, TaskState, evidence::digest};
use axum::{Json, Router, routing::post};

const ARGUMENTS: &str = r#"{"path":"a.rs","content":"x"}"#;

pub(super) fn events(chunks: &[serde_json::Value]) -> String {
    chunks.iter().map(|c| format!("data: {c}\n\n")).collect()
}

/// A call of `write_file` with the same provider ID every time, then an answer.
pub(super) fn reply(protocol: ModelProtocol, call: bool) -> String {
    if protocol == ModelProtocol::ChatCompat {
        let (delta, finish) = if call {
            let function = json!({"name":"write_file","arguments":ARGUMENTS});
            let tool = json!({"index":0,"id":"call_1","type":"function","function":function});
            (json!({"tool_calls":[tool]}), "tool_calls")
        } else {
            (json!({"content":"end"}), "stop")
        };
        let choice = json!({"index":0,"delta":delta,"finish_reason":finish});
        return events(&[json!({"choices":[choice]})]) + "data: [DONE]\n\n";
    }
    let (mut chunks, stop) = if call {
        let block = json!({"type":"tool_use","id":"call_1","name":"write_file","input":{}});
        let delta = json!({"type":"input_json_delta","partial_json":ARGUMENTS});
        let chunks = vec![
            json!({"type":"content_block_start","index":0,"content_block":block}),
            json!({"type":"content_block_delta","index":0,"delta":delta}),
            json!({"type":"content_block_stop","index":0}),
        ];
        (chunks, "tool_use")
    } else {
        let delta = json!({"type":"text_delta","text":"end"});
        let chunk = json!({"type":"content_block_delta","index":0,"delta":delta});
        (vec![chunk], "end_turn")
    };
    chunks.push(json!({"type":"message_delta","delta":{"stop_reason":stop}}));
    chunks.push(json!({"type":"message_stop"}));
    events(&chunks)
}

/// The results in a request, as the provider got them: (ID, content).
pub(super) fn results_of(request: &serde_json::Value) -> Vec<(String, String)> {
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let mut found = Vec::new();
    for message in request["messages"].as_array().into_iter().flatten() {
        if message["role"] == "tool" {
            found.push((text(&message["tool_call_id"]), text(&message["content"])));
        }
        for block in message["content"].as_array().into_iter().flatten() {
            if block["type"] == "tool_result" {
                found.push((text(&block["tool_use_id"]), text(&block["content"])));
            }
        }
    }
    found
}

async fn denied_write(manager: &mut ConversationManager) -> Result<()> {
    let (updates, asked) = mpsc::unbounded_channel();
    let answers = super::hooks::approval_responder(asked, false);
    manager
        .send_message("Write it".into(), Some(&updates))
        .await?;
    drop(updates);
    assert_eq!(answers.await??, ["write_file"]);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_denied_call_is_numbered_and_linked_across_pulses_and_a_restart() -> Result<()> {
    for (path, protocol) in [
        ("/v1/messages", ModelProtocol::MessagesV1),
        ("/v1/chat/completions", ModelProtocol::ChatCompat),
    ] {
        let (tx, mut received) = mpsc::unbounded_channel();
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let route = post(move |Json(request): Json<serde_json::Value>| async move {
            tx.send(request).unwrap();
            let call = count
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                .is_multiple_of(2);
            let header = [("content-type", "text/event-stream")];
            (header, reply(protocol, call))
        });
        let router = Router::new().route(path, route);
        let (server, address) = crate::test_support::spawn_axum_server(router).await;
        let mut config = crate::config::Config::default_for_tui();
        config.model_url = format!("http://{address}{path}");
        config.model_protocol = protocol;
        config.model_token = None;

        let temp = TempDir::new()?;
        let state = TaskState::state_dir_from(temp.path());
        TaskState::new("denied".into()).save(&state)?;
        let session = || -> Result<ConversationManager> {
            let operator = ToolOperator::new(temp.path().into());
            let mut manager = ConversationManager::new(ApiClient::new(&config)?, operator);
            let saved = TaskState::load(&state, "denied")?;
            let task = TaskDocumentCondenser.restore_from_snapshot(saved);
            manager.bind_task("denied", Some(task));
            Ok(manager)
        };
        let save_task = |manager: &ConversationManager| -> Result<()> {
            let task = manager.task_doc().expect("a task");
            TaskDocumentCondenser
                .persistable_snapshot(task)
                .save(&state)
        };
        let mut manager = session()?;
        for _ in 0..2 {
            denied_write(&mut manager).await?;
            save_task(&manager)?;
        }
        drop(manager);
        let mut restarted = session()?;
        denied_write(&mut restarted).await?;
        save_task(&restarted)?;
        server.abort();
        assert!(!temp.path().join("a.rs").exists());

        let saved = StateEnvelope::load_for_task(&state, "denied")?;
        let saved = serde_json::to_value(saved)?;
        let kept = saved["results"].as_array().expect("results");
        assert_eq!(kept.len(), 3, "{protocol:?} {kept:?}");
        let mut requests = Vec::new();
        while let Ok(request) = received.try_recv() {
            requests.push(request);
        }
        let deliveries = saved["deliveries"].as_array().expect("deliveries");
        assert_eq!(deliveries.len(), requests.len(), "{protocol:?}");
        let pulses: Vec<_> = deliveries.iter().map(|d| d["pulse"].as_u64()).collect();
        assert_eq!(pulses, [1, 1, 2, 2, 3, 3].map(Some), "{protocol:?}");
        // Each pulse: the request for the call, and the request with its result.
        for (n, numbers) in [(1, vec![1]), (3, vec![1, 2]), (5, vec![3])] {
            let delivery = &deliveries[n];
            assert!(delivery["unlinked_results"].is_null(), "{delivery}");
            let sent = results_of(&requests[n]);
            let shown = delivery["results"].as_array().expect("linked");
            assert_eq!(sent.len(), numbers.len(), "{protocol:?} {sent:?}");
            assert_eq!(shown.len(), numbers.len(), "{protocol:?} {delivery}");
            for ((shown, (id, content)), number) in shown.iter().zip(&sent).zip(numbers) {
                // The provider used one ID for every call.
                assert_eq!(id, "call_1");
                assert_eq!(shown["number"], number);
                assert_eq!(shown["provider_sha256"], digest(id));
                assert_eq!(shown["sha256"], digest(content));
            }
        }
    }
    Ok(())
}
