use super::*;
use crate::api::stream::StreamParser;
use crate::app::ModelProtocol;
use crate::app::runtime_tokio::{net::TcpListener, spawn};
use crate::local_api::declared_rename;
use futures::StreamExt;
use serde_json::json;
mod compact;
mod failures;
mod recorded_919;
mod retry_task;

const APIS: [ModelProtocol; 2] = [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1];
const EXACT: &str = "fn f(){let b=0;use_it(b);}\n";

fn request(route: &str, body: Value) -> Request<Body> {
    Request::post(route)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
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

async fn run_declared(verify: bool, protocol: ModelProtocol) {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    if !verify {
        std::fs::write(root.join(".vex/validate.toml"), "commands=[]").unwrap();
    }
    let reply = tool_reply(
        protocol,
        "exact",
        "apply_patch",
        json!({"path":"a.rs","content":EXACT}),
    );
    let (prompts, frames) = scripted(root, protocol, input, vec![reply]).await;
    check_declared(root, verify, &prompts, &frames);
}

async fn scripted(
    root: &std::path::Path,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let expected = replies.len();
    scripted_with_count(root, protocol, input, replies, expected).await
}

async fn scripted_with_count(
    root: &std::path::Path,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
    expected: usize,
) -> (Vec<Value>, Vec<Value>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    scripted_config(config, protocol, input, replies, expected, listener).await
}
async fn scripted_config(
    mut config: Config,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
    expected: usize,
    listener: TcpListener,
) -> (Vec<Value>, Vec<Value>) {
    config.model_url = format!("http://{}/model", listener.local_addr().unwrap());
    config.model_protocol = protocol;
    let prompts = Arc::new(std::sync::Mutex::new(Vec::new()));
    let capture = prompts.clone();
    let route = if protocol == ModelProtocol::ChatCompat {
        "/model/v1/chat/completions"
    } else {
        "/model/v1/messages"
    };
    let handler = move |axum::Json(payload): axum::Json<Value>| {
        let mut seen = capture.lock().unwrap();
        let reply = replies.get(seen.len()).cloned();
        seen.push(payload);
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
    let mock = axum::Router::new().route(route, axum::routing::post(handler));
    let server = spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let router = build_router(config);
    let response = router
        .clone()
        .oneshot(request(
            "/v1/pulses",
            json!({"type":"submit_input","request_id":"r","input":input}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let mut stream = response.into_body().into_data_stream();
    let mut parser = StreamParser::new();
    let mut frames = Vec::new();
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
                assert_eq!(decision.status(), 200);
            }
            frames.push(value);
        }
    }
    parser.finish().unwrap();
    server.abort();
    let prompts = std::mem::take(&mut *prompts.lock().unwrap());
    assert_eq!(prompts.len(), expected, "{protocol:?} {frames:?}");
    let ends: Vec<_> = frames
        .iter()
        .filter(|f| f["signal"]["type"] == "pulse_end")
        .collect();
    assert_eq!(ends.len(), 1, "{frames:?}");
    assert_eq!(ends[0], frames.last().unwrap());
    (prompts, frames)
}

fn check_declared(root: &std::path::Path, verify: bool, prompts: &[Value], frames: &[Value]) {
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
        frames.last().unwrap()["signal"]["status"],
        if verify { "completed" } else { "failed" },
        "{frames:?}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn f(){let b=0;use_it(b);}\n"
    );
    if !verify {
        assert_eq!(
            frames[frames.len() - 2]["signal"]["code"],
            "verification_not_run"
        );
        assert!(!root.join("checks").exists());
        return;
    }
    assert_eq!(
        std::fs::read_to_string(root.join("checks")).unwrap(),
        "checked\n"
    );
}

const BEFORE: &str =
    "fn f(){\nlet a=0;use_it(a);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";
const AFTER: &str =
    "fn f(){\nlet b=0;use_it(b);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";

fn with_missing_name(policy: &str, scope: &str) -> String {
    let both = policy.replace("Rename a to b", "Rename a to b and lost to found");
    format!(
        "{both}\n[[task.bindings]]\nfile='a.rs'\nidentifier='lost'\nreplacement='found'\nscope={{ {scope} }}"
    )
}

const SCOPES: [(&str, &str); 2] = [
    ("function='f'", "function f"),
    ("first=2,last=2,before='fn f(){',after='}'", "lines 2-2"),
];

#[tokio::test]
async fn served_refuses_missing_original_identifier_before_any_request() {
    for protocol in APIS {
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
            let (requests, frames) =
                scripted_with_count(root, protocol, policy, vec![reply], 0).await;
            assert!(requests.is_empty());
            assert_eq!(frames.last().unwrap()["signal"]["status"], "failed");
            let reason = format!("Missing identifier lost in a.rs ({label})");
            assert!(
                frames.iter().any(|e| e["signal"]["message"]
                    .as_str()
                    .is_some_and(|s| s.contains(&reason))),
                "{frames:?}"
            );
            assert!(
                !frames
                    .iter()
                    .any(|e| e["signal"]["type"] == "approval_request")
            );
            assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), BEFORE);
            assert!(!root.join("checks").exists());
        }
    }
}

#[tokio::test]
async fn round_limit_refuses_a_final_write_on_both_protocols() {
    let _lock = crate::test_support::ENV_LOCK.lock().await;
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let before = std::fs::read(root.join("a.rs")).unwrap();
        let mut replies: Vec<_> = (1..=12)
            .map(|offset| {
                tool_reply(
                    protocol,
                    &format!("read-{offset}"),
                    "read_file",
                    json!({"path":"a.rs","offset":offset}),
                )
            })
            .collect();
        replies.push(tool_reply(
            protocol,
            "late",
            "apply_patch",
            json!({"path":"a.rs","content":EXACT}),
        ));
        let (_, frames) = scripted(root, protocol, input, replies).await;
        let signals: Vec<_> = frames.iter().map(|frame| &frame["signal"]).collect();
        assert_eq!(std::fs::read(root.join("a.rs")).unwrap(), before);
        assert!(!signals.iter().any(|s| s["type"] == "approval_request"));
        assert!(
            signals
                .iter()
                .any(|s| s["type"] == "max_turns_reached" && s["max_turns"] == 12),
            "{signals:?}"
        );
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(!root.join("checks").exists());
    }
}
