//! Serve scripted replies through both request formats and the real approval path.
use super::*;
use crate::api::stream::StreamParser;
use crate::app::ModelProtocol;
use crate::app::runtime_tokio::{net::TcpListener, spawn};
use futures::StreamExt;
use serde_json::json;
use std::path::Path;

mod ordered;

pub(super) const APIS: [ModelProtocol; 2] = [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1];
pub(super) const EXACT: &str = "fn f(){let b=0;use_it(b);}\n";

pub(super) fn request(route: &str, body: Value) -> Request<Body> {
    Request::post(route)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub(super) fn tool_reply(protocol: ModelProtocol, id: &str, name: &str, args: Value) -> String {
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

pub(super) async fn scripted_config(
    mut config: Config,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
    expected: std::ops::RangeInclusive<usize>,
) -> (Vec<Value>, Vec<Value>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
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
    assert!(expected.contains(&prompts.len()), "{protocol:?} {frames:?}");
    let ends: Vec<_> = frames
        .iter()
        .filter(|f| f["signal"]["type"] == "pulse_end")
        .collect();
    assert_eq!(ends.len(), 1, "{frames:?}");
    assert_eq!(ends[0], frames.last().unwrap());
    (prompts, frames)
}

pub(super) fn done(protocol: ModelProtocol) -> String {
    if protocol == ModelProtocol::ChatCompat {
        return "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"DONE\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into();
    }
    [
        json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"DONE"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}}),
        json!({"type":"message_stop"})
    ].into_iter().map(|frame|format!("data: {frame}\n\n")).collect()
}

pub(super) async fn run(
    root: &Path,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    config.api_client.read_profile.context_tokens = Some(4096);
    config.api_client.read_profile.targeted = true;
    config.model_profile.max_tokens = 512;
    scripted(config, protocol, input, replies).await
}

pub(super) fn user_text(request: &Value) -> String {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "user")
        .filter_map(|m| {
            m["content"]
                .as_str()
                .or_else(|| m["content"][0]["text"].as_str())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) async fn scripted(
    config: Config,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let expected = replies.len();
    let (requests, frames) =
        scripted_config(config, protocol, input, replies, expected..=expected).await;
    (
        requests,
        frames.into_iter().map(|mut f| f["signal"].take()).collect(),
    )
}
