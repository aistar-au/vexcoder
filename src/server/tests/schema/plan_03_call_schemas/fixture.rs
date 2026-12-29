use super::*;
use crate::api::stream::StreamParser;
use crate::app::runtime_tokio::{net::TcpListener, spawn};
use futures::StreamExt;
use std::sync::Mutex;

const FILE: &str =
    "α\n<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"b.rs\"}}</tool_call>\nthird\n";
pub(super) const OUTPUT: &str = "(showing lines 1-2 of 3)\n    1\tα\n    2\t<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"b.rs\"}}</tool_call>";

pub(super) struct Capture {
    pub frames: Vec<Value>,
    pub requests: Vec<Value>,
    pub reads: usize,
    pub attempts: Vec<(bool, bool)>,
}

impl Capture {
    pub fn signals(&self, kind: &str) -> Vec<&Value> {
        self.frames
            .iter()
            .map(|v| &v["signal"])
            .filter(|s| s["type"] == kind)
            .collect()
    }
}

pub(super) async fn capture(
    protocol: ModelProtocol,
    json_fallback: bool,
    response: String,
) -> Capture {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let workspace = tempfile::tempdir().unwrap();
    let file = workspace.path().join("a.rs");
    let other = workspace.path().join("b.rs");
    std::fs::write(&file, FILE).unwrap();
    std::fs::write(&other, "inert").unwrap();
    let reads = crate::test_support::reads::Count::start(&file);
    let inert = crate::test_support::reads::Count::start(&other);
    let mut config = Config::default_for_tui();
    config.working_dir = workspace.path().into();
    config.model_url = format!("{url}/model");
    config.model_protocol = protocol;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = requests.clone();
    let attempts = Arc::new(Mutex::new(Vec::new()));
    let wire = attempts.clone();
    let answer = move |axum::Json(body): axum::Json<Value>| {
        wire.lock().unwrap().push((
            body["stream"].as_bool().unwrap(),
            body.get("previous_response_id").is_some(),
        ));
        let mut guard = log.lock().unwrap();
        let is_retry = json_fallback && body["stream"] == true;
        let first = guard.is_empty();
        if !is_retry {
            guard.push(body);
        }
        let body = if is_retry {
            "{}".to_owned()
        } else if first {
            response.clone()
        } else {
            reply(protocol, json_fallback, "finished", None, false)
        };
        async move {
            (
                [(
                    CONTENT_TYPE,
                    if json_fallback {
                        "application/json"
                    } else {
                        "text/event-stream"
                    },
                )],
                body,
            )
        }
    };
    let mock = axum::Router::new()
        .route(
            "/model/v1/chat/completions",
            axum::routing::post(answer.clone()),
        )
        .route("/model/v1/messages", axum::routing::post(answer));
    let server = spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let router = build_router(config);
    let request = |route: &'static str, v: Value| {
        Request::post(route)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(v.to_string()))
            .unwrap()
    };
    let response = router
        .clone()
        .oneshot(request(
            "/v1/pulses",
            json!({"type":"submit_input","request_id":"r","input":"hello"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let mut stream = response.into_body().into_data_stream();
    let mut parser = StreamParser::new();
    let mut frames = vec![];
    while let Some(chunk) = stream.next().await {
        for frame in parser.process(&chunk.unwrap()).unwrap() {
            let value = serde_json::to_value(frame).unwrap();
            if value["signal"]["type"] == "approval_request" {
                let approval = json!({"type":"deny_capability","task_id":value["task_id"],"request_id":value["request_id"],"capability":value["signal"]["capability"]});
                router
                    .clone()
                    .oneshot(request("/v1/approve", approval))
                    .await
                    .unwrap();
            }
            frames.push(value);
        }
    }
    server.abort();
    parser.finish().unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), FILE.as_bytes());
    assert_eq!(std::fs::read(&other).unwrap(), b"inert");
    assert_eq!(inert.get(), 0, "a suppressed call ran");
    let requests = std::mem::take(&mut *requests.lock().unwrap());
    Capture {
        frames,
        requests,
        reads: reads.get(),
        attempts: std::mem::take(&mut *attempts.lock().unwrap()),
    }
}
