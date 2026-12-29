use super::*;
use crate::api::stream::StreamParser;
use crate::app::ModelProtocol;
use crate::app::runtime_tokio::{net::TcpListener, spawn};
use crate::local_api::declared_rename;
use futures::StreamExt;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

mod bindings;
mod failures;
mod retry_task;

fn request(route: &str, body: Value) -> Request<Body> {
    Request::post(route)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn edit_reply(protocol: ModelProtocol) -> String {
    let args = json!({"path":"a.rs","content":"fn f(){let b=0;use_it(b);}\n"});
    tool_reply(protocol, "exact", "apply_patch", args)
}

fn tool_reply(protocol: ModelProtocol, id: &str, name: &str, args: Value) -> String {
    if protocol == ModelProtocol::MessagesV1 {
        return [
            json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":args.to_string()}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}),
            json!({"type":"message_stop"})
        ].into_iter().map(|frame|format!("data: {frame}\n\n")).collect();
    }
    let call = json!({"index":0,"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}});
    let frame = json!({"choices":[{"index":0,"delta":{"tool_calls":[call]},"finish_reason":null}]});
    let stop = json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
    format!("data: {frame}\n\ndata: {stop}\n\ndata: [DONE]\n\n")
}

#[tokio::test]
async fn served_pulse_stops_after_declared_edit() {
    run_declared(true, ModelProtocol::ChatCompat).await;
    run_declared(true, ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn served_empty_suite_never_reports_success() {
    run_declared(false, ModelProtocol::ChatCompat).await;
}

async fn scripted(
    config: Config,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let expected = replies.len();
    scripted_with_count(config, protocol, input, replies, expected).await
}

async fn scripted_with_count(
    mut config: Config,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
    expected: usize,
) -> (Vec<Value>, Vec<Value>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let route = match protocol {
        ModelProtocol::ChatCompat => "/model/v1/chat/completions",
        _ => "/model/v1/messages",
    };
    let count = Arc::new(AtomicUsize::new(0));
    let handler = move |axum::Json(body): axum::Json<Value>| {
        tx.send(body).unwrap();
        let reply = replies.get(count.fetch_add(1, Ordering::SeqCst)).cloned();
        async move {
            match reply {
                Some(data) => (StatusCode::OK, [(CONTENT_TYPE, "text/event-stream")], data),
                None => (
                    StatusCode::BAD_REQUEST,
                    [(CONTENT_TYPE, "text/plain")],
                    "Unexpected request".into(),
                ),
            }
        }
    };
    let provider = axum::Router::new().route(route, axum::routing::post(handler));
    let (server, addr) = crate::test_support::spawn_axum_server(provider).await;
    config.model_url = format!("http://{addr}/model");
    config.model_protocol = protocol;
    let router = build_router(config);
    let response = router
        .clone()
        .oneshot(request(
            "/v1/pulses",
            json!({"type":"submit_input","request_id":"r","input":input}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body().into_data_stream();
    let mut parser = StreamParser::new();
    let mut signals = Vec::new();
    while let Some(chunk) = tokio::time::timeout(std::time::Duration::from_secs(10), stream.next())
        .await
        .unwrap()
    {
        for frame in parser.process(&chunk.unwrap()).unwrap() {
            let value = serde_json::to_value(frame).unwrap();
            crate::wire::validate(&value).unwrap();
            let signal = &value["signal"];
            if signal["type"] == "approval_request" {
                let approval = json!({"type":"approve_capability","task_id":value["task_id"],"request_id":value["request_id"],"capability":signal["capability"],"scope":signal["scope"]});
                let decision = router
                    .clone()
                    .oneshot(request("/v1/approve", approval))
                    .await
                    .unwrap();
                assert_eq!(decision.status(), StatusCode::OK);
            }
            signals.push(signal.clone());
        }
    }
    parser.finish().unwrap();
    server.abort();
    let requests: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert_eq!(
        requests.len(),
        expected,
        "{protocol:?} {:?}",
        signals.iter().rev().take(3).collect::<Vec<_>>()
    );
    let ends: Vec<_> = signals
        .iter()
        .filter(|s| s["type"] == "pulse_end")
        .collect();
    assert_eq!(ends.len(), 1, "{signals:?}");
    assert_eq!(ends[0], signals.last().unwrap());
    (requests, signals)
}

async fn run_declared(verify: bool, protocol: ModelProtocol) {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    if !verify {
        std::fs::write(root.join(".vex/validate.toml"), "commands=[]").unwrap();
    }
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    let (prompts, signals) = scripted(config, protocol, input, vec![edit_reply(protocol)]).await;
    assert_eq!(prompts.len(), 1, "extra request after exact edit");
    let user = prompts[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "user")
        .unwrap();
    let content = &user["content"];
    if let Some(blocks) = content.as_array() {
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["text"], "Rename a to b in a.rs.");
    } else {
        assert_eq!(content, "Rename a to b in a.rs.");
    }
    assert!(!prompts[0].to_string().contains("[task]"));
    assert_eq!(
        signals.last().unwrap()["status"],
        if verify { "completed" } else { "failed" },
        "{signals:?}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn f(){let b=0;use_it(b);}\n"
    );
    if !verify {
        assert_eq!(signals[signals.len() - 2]["code"], "verification_not_run");
        assert!(!root.join("checks").exists());
        return;
    }
    assert_eq!(
        std::fs::read_to_string(root.join("checks")).unwrap(),
        "checked\n"
    );
}

#[tokio::test]
async fn both_routes_send_the_same_first_request_with_restricted_tools() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut config = Config::default_for_tui();
        let workspace = tempfile::tempdir().unwrap();
        config.working_dir = workspace.path().into();
        config.model_url = format!("http://{}/model", listener.local_addr().unwrap());
        config.model_protocol = protocol;
        config.api_client.read_profile.context_tokens = Some(4096);
        config.api_client.read_profile.targeted = true;
        config.model_profile.max_tokens = 512;
        let route = match protocol {
            ModelProtocol::ChatCompat => "/model/v1/chat/completions",
            _ => "/model/v1/messages",
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let capture = move |body: axum::body::Bytes| {
            tx.send(body).unwrap();
            async { (StatusCode::BAD_REQUEST, "End of scripted request capture") }
        };
        let provider = axum::Router::new().route(route, axum::routing::post(capture));
        let server = spawn(async move { axum::serve(listener, provider).await.unwrap() });
        let policy = declared_rename(workspace.path());
        let router = build_router(config);
        let mut first = Vec::new();
        for (id, input) in [
            ("plain", "Rename a to b in a.rs."),
            ("edit", policy.as_str()),
        ] {
            let response = router
                .clone()
                .oneshot(request(
                    "/v1/pulses",
                    json!({"type":"submit_input","task_id":id,"request_id":id,"input":input}),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                to_bytes(response.into_body(), 1_000_000),
            )
            .await
            .unwrap()
            .unwrap();
            first.push(rx.try_recv().expect("first request"));
            assert!(rx.try_recv().is_err(), "unexpected additional request");
        }
        server.abort();
        let plain: Value = serde_json::from_slice(&first[0]).unwrap();
        let edit: Value = serde_json::from_slice(&first[1]).unwrap();
        assert_eq!(plain, edit, "first request differs for {protocol:?}");
        assert_eq!(first[0], first[1]);
        assert!(
            plain["tools"]
                .as_array()
                .is_some_and(|tools| !tools.is_empty())
        );
        let body = std::str::from_utf8(&first[1]).unwrap();
        assert!(body.contains("Rename a to b in a.rs."));
        for absent in ["[coding prompt:", "codebase_search", "[task]"] {
            assert!(!body.contains(absent), "unexpected {absent}");
        }
    }
}

#[tokio::test]
async fn served_refuses_missing_original_identifier_before_any_request() {
    use bindings::*;
    for protocol in failures::APIS {
        for (scope, label) in SCOPES {
            let workspace = tempfile::tempdir().unwrap();
            let root = workspace.path();
            let policy = with_missing_name(&declared_rename(root), scope);
            std::fs::write(root.join("a.rs"), BEFORE).unwrap();
            let reply = tool_reply(
                protocol,
                "first",
                "apply_patch",
                json!({"path":"a.rs","content":AFTER}),
            );
            let mut config = Config::default_for_tui();
            config.working_dir = root.into();
            let (requests, frames) =
                scripted_with_count(config, protocol, policy, vec![reply], 0).await;
            assert!(requests.is_empty());
            assert_eq!(frames.last().unwrap()["status"], "failed");
            let reason = format!("Missing identifier lost in a.rs ({label})");
            assert!(
                frames
                    .iter()
                    .any(|e| e["message"].as_str().is_some_and(|s| s.contains(&reason))),
                "{frames:?}"
            );
            assert!(!frames.iter().any(|e| e["type"] == "approval_request"));
            assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), BEFORE);
            assert!(!root.join("checks").exists());
        }
    }
}
