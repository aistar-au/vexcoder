use super::*;
use crate::api::stream::StreamParser;
use crate::app::ModelProtocol;
use crate::app::runtime_tokio::{net::TcpListener, spawn};
use crate::local_api::declared_rename;
use futures::StreamExt;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

fn request(route: &str, body: Value) -> Request<Body> {
    Request::post(route)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn edit_reply() -> String {
    let args = json!({"path":"a.rs","content":"fn f(){let b=0;use_it(b);}\n"});
    let call = json!({"index":0,"id":"exact","type":"function","function":{"name":"apply_patch","arguments":args.to_string()}});
    let frame = json!({"choices":[{"index":0,"delta":{"tool_calls":[call]},"finish_reason":null}]});
    let stop = json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
    format!("data: {frame}\n\ndata: {stop}\n\ndata: [DONE]\n\n")
}

#[tokio::test]
async fn served_pulse_stops_after_declared_edit() {
    run_declared(true).await;
}

#[tokio::test]
async fn served_empty_suite_never_reports_success() {
    run_declared(false).await;
}

async fn run_declared(verify: bool) {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    if !verify {
        std::fs::write(root.join(".vex/validate.toml"), "commands=[]").unwrap();
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    config.model_url = format!("http://{}/model", listener.local_addr().unwrap());
    config.model_protocol = ModelProtocol::ChatCompat;
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let mock=axum::Router::new().route("/model/v1/chat/completions",axum::routing::post(move || {
        let reply=if calls.fetch_add(1,Ordering::SeqCst)==0 {
            edit_reply()
        }else{
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"extra\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into()
        };
        async move { ([(CONTENT_TYPE,"text/event-stream")],reply) }
    }));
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
    assert_eq!(
        count.load(Ordering::SeqCst),
        1,
        "extra request after exact edit"
    );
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
