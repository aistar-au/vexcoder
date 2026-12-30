use super::*;
#[tokio::test]
async fn plan_06_bootstrap_binds_the_saved_task_before_first_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = dir.path().to_owned();
    let mut state = TaskState::new("resumed".into());
    state.status = TaskStatus::Cancelled;
    let opts = BatchRunOpts {
        resume_state: Some(state.clone()),
        ..Default::default()
    };
    let (_, mut batch, id) = build_batch_runtime(&config, "continue".into(), opts).unwrap();
    let (_, mut screen) = crate::app::build_runtime_with_resume(config, state).unwrap();
    assert_eq!(id, "resumed");
    for ctx in [&mut batch, &mut screen] {
        assert_eq!(ctx.test_task_status().await, TaskStatus::Cancelled);
        ctx.shutdown_resources().await;
    }
}

use crate::runtime::ModelProtocol;
use crate::test_support::{RequestLog, spawn_axum_server};
use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use std::time::Duration;
const PROTOCOLS: [ModelProtocol; 2] = [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1];

fn events(frames: &[Value]) -> String {
    frames.iter().map(|f| format!("data: {f}\n\n")).collect()
}

fn answer(protocol: ModelProtocol) -> String {
    match protocol {
        ModelProtocol::ChatCompat => events(&[
            json!({"choices":[{"index":0,"delta":{"content":"ok"},"finish_reason":null}]}),
            json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}),
        ]),
        ModelProtocol::MessagesV1 => events(&[
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
            json!({"type":"message_stop"}),
        ]),
    }
}

use crate::app::{ExecutionProfile, build_task_context};
use crate::runtime::EditLoop;

#[tokio::test]
async fn plan_06_bootstrap_profiles_share_instructions_and_tools() {
    use ExecutionProfile::*;
    for protocol in PROTOCOLS {
        let requests = RequestLog::default();
        let log = requests.clone();
        let reply = post(move |Json(body): Json<Value>| {
            log.lock().unwrap().push(body);
            async move { ([("content-type", "text/event-stream")], answer(protocol)) }
        });
        let router = Router::new()
            .route("/v1/chat/completions", reply.clone())
            .route("/v1/messages", reply);
        let (server, addr) = spawn_axum_server(router).await;
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default_for_tui();
        cfg.working_dir = dir.path().to_owned();
        cfg.model_url = format!("http://{addr}");
        cfg.model_protocol = protocol;
        cfg.undo.enabled = true;
        std::fs::write(dir.path().join("AGENTS.md"), "Use the workspace glossary.").unwrap();
        for (profile, edit) in [
            (Interactive, false),
            (Api, false),
            (Api, true),
            (Batch, true),
        ] {
            let (mut ctx, mut rx, info) = build_task_context(&cfg, profile).unwrap();
            assert_eq!(info.instruction_manifest.len(), 1);
            assert_eq!(ctx.is_undo_enabled(), profile != Batch);
            ctx.bind_task("shared", None);
            if edit {
                let driver = EditLoop::new("shared".into())
                    .with_max_turns(1)
                    .with_profile(cfg.model_profile.clone())
                    .with_working_dir(cfg.working_dir.clone());
                ctx.start_edit_loop(driver, "explain".into());
            } else {
                ctx.start_pulse("explain".into());
            }
            tokio::time::timeout(Duration::from_secs(6), async {
                loop {
                    match rx.recv().await.unwrap() {
                        UiUpdate::PulseComplete | UiUpdate::EditLoopComplete { .. } => break,
                        UiUpdate::Error(e) => panic!("{e}"),
                        _ => {}
                    }
                }
            })
            .await
            .unwrap();
            ctx.shutdown_resources().await;
            assert!(rx.try_recv().is_err());
        }
        server.abort();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        for request in requests.iter() {
            assert!(request.to_string().contains("Use the workspace glossary."));
            assert!(!request["tools"].as_array().unwrap().is_empty());
            assert_eq!(request["tools"], requests[0]["tools"]);
        }
    }
}
