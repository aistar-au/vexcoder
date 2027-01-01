//! A second attempt of an edit task drops the rounds of the first one, and the next receipt says
//! so. The edit loop itself is run, on both APIs.
use super::result_provenance::{events, reply};
use super::*;
use crate::runtime::task_state::{StateEnvelope, TaskState};
use crate::runtime::{EditLoop, ModelProtocol};
use crate::test_support::RuntimeContext;
use axum::{Router, routing::post};
use tokio_util::sync::CancellationToken;

/// Reads in the first attempt. With the task they make more messages than a retry keeps.
const READS: usize = 8;

fn read(protocol: ModelProtocol, n: usize) -> String {
    let (id, arguments) = (
        format!("call_{n}"),
        json!({"path":format!("f{n}")}).to_string(),
    );
    if protocol == ModelProtocol::ChatCompat {
        let function = json!({"name":"read_file","arguments":arguments});
        let tool = json!({"index":0,"id":id,"type":"function","function":function});
        let delta = json!({"tool_calls":[tool]});
        let choice = json!({"index":0,"delta":delta,"finish_reason":"tool_calls"});
        return events(&[json!({"choices":[choice]})]) + "data: [DONE]\n\n";
    }
    let block = json!({"type":"tool_use","id":id,"name":"read_file","input":{}});
    let delta = json!({"type":"input_json_delta","partial_json":arguments});
    events(&[
        json!({"type":"content_block_start","index":0,"content_block":block}),
        json!({"type":"content_block_delta","index":0,"delta":delta}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
        json!({"type":"message_stop"}),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_attempt_names_the_rounds_that_it_dropped() -> Result<()> {
    for (path, protocol) in [
        ("/v1/messages", ModelProtocol::MessagesV1),
        ("/v1/chat/completions", ModelProtocol::ChatCompat),
    ] {
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let route = post(move || async move {
            let n = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let header = [("content-type", "text/event-stream")];
            let body = if n < READS {
                read(protocol, n)
            } else {
                reply(protocol, false)
            };
            (header, body)
        });
        let router = Router::new().route(path, route);
        let (server, address) = crate::test_support::spawn_axum_server(router).await;
        let mut config = crate::config::Config::default_for_tui();
        config.model_url = format!("http://{address}{path}");
        config.model_protocol = protocol;
        config.model_token = None;

        let temp = TempDir::new()?;
        for n in 0..READS {
            std::fs::write(temp.path().join(format!("f{n}")), format!("line {n}\n"))?;
        }
        let state = TaskState::state_dir_from(temp.path());
        TaskState::new("retry".into()).save(&state)?;
        let operator = ToolOperator::new(temp.path().into());
        let manager = ConversationManager::new(ApiClient::new(&config)?, operator);
        let (updates, mut seen) = crate::runtime::inbox::channel();
        tokio::spawn(async move { while seen.recv().await.is_some() {} });
        let mut context = RuntimeContext::new(manager, updates, CancellationToken::new());
        context.bind_task("retry", None);
        // Nothing is edited, so the first attempt is followed by a second.
        EditLoop::new("Edit the files".into())
            .with_working_dir(temp.path().into())
            .with_max_turns(2)
            .run(
                "Edit the files".into(),
                &mut context,
                &CancellationToken::new(),
            )
            .await?;
        server.abort();

        let saved = serde_json::to_value(StateEnvelope::load_for_task(&state, "retry")?)?;
        let deliveries = saved["deliveries"].as_array().expect("receipts");
        let retried: Vec<_> = deliveries
            .iter()
            .flat_map(|d| {
                d["rewrites"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(move |r| (d, r))
            })
            .filter(|(_, rewrite)| rewrite["cause"] == "retry")
            .collect();
        assert!(!retried.is_empty(), "{protocol:?} {deliveries:?}");
        assert_eq!(retried[0].0["pulse"], 2, "{protocol:?}");
        let sources = retried[0].1["sources"].as_array().expect("sources");
        assert!(!sources.is_empty(), "{protocol:?} {}", retried[0].1);
    }
    Ok(())
}
