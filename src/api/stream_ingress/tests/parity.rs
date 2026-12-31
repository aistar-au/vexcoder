use super::*;
use crate::runtime::{RuntimeSignal, json_handoff::CallOrigin};
use axum::{Router, body::Bytes, http::header, routing::post};
use futures::TryStreamExt;
use std::sync::{Arc, Mutex};

fn sse(items: &[Value]) -> String {
    items
        .iter()
        .map(|item| format!("data: {item}\n\n"))
        .collect()
}

async fn capture(
    protocol: ModelProtocol,
    reply: String,
    fallback: bool,
    remote: bool,
) -> Vec<RuntimeEnvelope> {
    let (frames, error) = capture_stream(protocol, reply, fallback, remote).await;
    assert!(error.is_none(), "{error:?}");
    frames
}

async fn capture_stream(
    protocol: ModelProtocol,
    reply: String,
    fallback: bool,
    remote: bool,
) -> (Vec<RuntimeEnvelope>, Option<String>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let count = seen.clone();
    let app = Router::new().route(
        "/",
        post(move |payload: Bytes| {
            let mut bodies = count.lock().unwrap();
            bodies.push(serde_json::from_slice::<Value>(&payload).unwrap());
            let body = if fallback && bodies.len() == 1 {
                String::new()
            } else {
                reply.clone()
            };
            async move {
                (
                    [(
                        header::CONTENT_TYPE,
                        if fallback {
                            "application/json"
                        } else {
                            "text/event-stream"
                        },
                    )],
                    body,
                )
            }
        }),
    );
    let (server, addr) = crate::test_support::spawn_axum_server(app).await;
    let host = if remote { "model.invalid" } else { "127.0.0.1" };
    let http = reqwest::Client::builder()
        .no_proxy()
        .resolve(host, addr)
        .build()
        .unwrap();
    let request = PreparedRequest::encode(
        format!("http://{host}:{}/", addr.port()),
        Default::default(),
        json!({"stream":true,"max_tokens":512}),
    )
    .unwrap();
    // The first frame can fail when opening the stream. Keep any earlier
    // dispatches visible when a later frame fails.
    let mut frames = Vec::new();
    let outcome = async {
        let mut stream = super::super::open_signal_stream(http, request, protocol, "probe").await?;
        while let Some(frame) = stream.try_next().await? {
            frames.push(frame);
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    let error = outcome.err().map(|e| e.to_string());
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.emitted_at, "2026-05-12T00:00:00.000Z");
        assert_eq!(frame.task_id, "api_stream_41");
        assert_eq!(frame.seq as usize, index + 1);
    }
    server.abort();
    let _ = server.await;
    let bodies = seen.lock().unwrap();
    assert_eq!(bodies.len(), 1 + usize::from(fallback));
    for (n, b) in bodies.iter().enumerate() {
        assert_eq!(*b, json!({"stream":n==0,"max_tokens":512}));
    }
    (frames, error)
}

fn extract(frames: &[RuntimeEnvelope]) -> Vec<(String, Value)> {
    frames
        .iter()
        .filter_map(|f| match (&f.call_origin, &f.signal) {
            (
                Some(CallOrigin::Native { id }),
                RuntimeSignal::ToolCallStarted {
                    arguments,
                    tool_name,
                    ..
                },
            ) => {
                assert_eq!(tool_name, "read_file");
                Some((id.clone(), arguments.clone()))
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn plan_04_protocol_parity() {
    crate::test_support::PARITY_INPUT
        .scope(
            (41, "2026-05-12T00:00:00.000Z".parse().unwrap()),
            compare_transports(),
        )
        .await;
}

async fn compare_transports() {
    recovery::recovery_parity().await;
    use ModelProtocol::{ChatCompat, MessagesV1};
    let args = |p: &str| json!({"path":p});
    let call = |p: &str| json!({"id":p,"type":"function","function":{"name":"read_file","arguments":args(p).to_string()}});
    let complete = json!({"choices":[{"index":0,"message":{"tool_calls":[call("A"),call("B")]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":7,"completion_tokens":3}});
    let chunk = |d: Value| json!({"choices":[{"index":0,"delta":d}]});
    let start = chunk(json!({"tool_calls":[
       {"index":0,"id":"A","type":"function","function":{"name":"read_file","arguments":"{"}},
       {"index":1,"id":"B","type":"function","function":{"name":"read_file","arguments":"{"}}
    ]}));
    let finish = json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
    let calls = chunk(
        json!({"tool_calls":[{"index":1,"function":{"arguments":"\"path\":\"B\"}"}},{"index":0,"function":{"arguments":"\"path\":\"A\"}"}}]}),
    );
    let chat = sse(&[
        start.clone(),
        calls.clone(),
        finish.clone(),
        json!({"choices":[],"usage":complete["usage"]}),
    ]) + "data: [DONE]\n\n";
    let block = |p: &str| json!({"id":p,"type":"tool_use","name":"read_file","input":args(p)});
    let message = json!({"id":"m","model":"test","role":"assistant","content":[block("A"),block("B")],"stop_reason":"tool_use","usage":{"input_tokens":7,"output_tokens":3}});
    let mut events = vec![
        json!({"type":"ping"}),
        json!({"type":"message_start","message":{"id":"m","model":"test","role":"assistant","content":[],"usage":{"input_tokens":7}}}),
    ];
    for (i, p) in ["A", "B"].iter().enumerate() {
        events.push(json!({"type":"content_block_start","index":i,"content_block":{"type":"tool_use","id":p,"name":"read_file","input":{}}}));
        for part in ["{", &args(p).to_string()[1..]] {
            events.push(json!({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":part}}));
        }
        events.push(json!({"type":"content_block_stop","index":i}));
    }
    events.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":3}}));
    events.push(json!({"type":"message_stop"}));
    for (proto, wire, json) in [
        (MessagesV1, sse(&events), message),
        (ChatCompat, chat, complete),
    ] {
        for (fallback, remote) in [(false, true), (false, false), (true, false)] {
            let frames = capture(
                proto,
                if fallback {
                    json.to_string()
                } else {
                    wire.clone()
                },
                fallback,
                remote,
            )
            .await;
            assert_eq!(
                extract(&frames),
                [("A".into(), args("A")), ("B".into(), args("B"))],
                "{proto:?} {fallback} {frames:?}"
            );
            assert!(
                matches!(&frames.last().unwrap().signal,RuntimeSignal::PulseEnd{usage:Some(u),..} if (u.input,u.output)==(7,3)),
                "{frames:?}"
            );
        }
    }
    for (protocol, bad) in [
        (
            ChatCompat,
            json!({"choices":[{"index":1,"message":{"content":"wrong"},"finish_reason":"stop"}]}),
        ),
        (
            ChatCompat,
            json!({"choices":[{"index":0,"message":{"refusal":"declined"},"finish_reason":"stop"}]}),
        ),
        (
            MessagesV1,
            json!({"content":[block("A")],"stop_reason":"refusal"}),
        ),
        (
            MessagesV1,
            json!({"content":[{"type":"thinking","thinking":"hidden"}],"stop_reason":"end_turn"}),
        ),
        (
            ChatCompat,
            json!({"choices":[{"message":{"reasoning":"hidden"},"finish_reason":"stop"}]}),
        ),
    ] {
        let output = capture(protocol, bad.to_string(), true, false).await;
        assert!(extract(&output).is_empty());
        assert!(
            matches!(output.last().unwrap().signal, RuntimeSignal::Error { .. }),
            "{output:?}"
        );
        assert!(!serde_json::to_string(&output).unwrap().contains("hidden"));
    }
    for bad in [
        vec![start.clone(), calls.clone()],
        vec![
            start.clone(),
            calls.clone(),
            chunk(json!({"refusal":"declined"})),
            finish.clone(),
        ],
        vec![
            start.clone(),
            calls.clone(),
            json!({"choices":[{"index":1,"delta":{},"finish_reason":"stop"}]}),
            finish.clone(),
        ],
        vec![
            start,
            calls,
            json!({"choices":[{"index":0,"delta":{}},{"index":1,"delta":{}}]}),
            finish,
        ],
    ] {
        let out = capture(ChatCompat, sse(&bad), false, false).await;
        assert!(
            extract(&out).is_empty(),
            "unsupported round released a call: {bad:?}"
        );
        assert!(matches!(
            out.last().unwrap().signal,
            RuntimeSignal::Error { .. }
        ));
    }
}

#[tokio::test]
async fn server_evidence_keeps_identity_without_local_dispatch() {
    crate::test_support::PARITY_INPUT
        .scope(
            (41, "2026-05-12T00:00:00.000Z".parse().unwrap()),
            compare_server_results(),
        )
        .await;
}

async fn compare_server_results() {
    let blocks = json!([
        {"type":"server_tool_use","id":"svc","name":"web_search","input":{}},
        {"type":"web_search_tool_result","tool_use_id":"svc","content":[{"id":"one"},{"id":"two"}]},
        {"type":"tool_result","tool_use_id":"remote","content":"response"}
    ]);
    let mut wire = vec![
        json!({"type":"message_start","message":{"id":"m","model":"test","role":"assistant","content":[]}}),
    ];
    for (i, b) in blocks.as_array().unwrap().iter().enumerate() {
        wire.push(json!({"type":"content_block_start","index":i,"content_block":b}));
        wire.push(json!({"type":"content_block_stop","index":i}));
    }
    wire.push(json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}));
    wire.push(json!({"type":"message_stop"}));
    let full = json!({"id":"m","model":"test","role":"assistant","content":blocks,"stop_reason":"end_turn"});
    let a = capture(ModelProtocol::MessagesV1, sse(&wire), false, false).await;
    let b = capture(ModelProtocol::MessagesV1, full.to_string(), true, false).await;
    assert_eq!(a, b);
    let results = a
        .iter()
        .filter_map(|f| match &f.signal {
            RuntimeSignal::ToolCallStarted { .. } => {
                panic!("provider result requested local dispatch")
            }
            RuntimeSignal::ToolCallCompleted { evidence, .. } => Some(evidence.as_ref().unwrap()),
            _ => None,
        })
        .collect::<Vec<_>>();
    use crate::tool_evidence::Source;
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].provider_id.as_deref(), Some("svc"));
    assert_eq!(results[0].source, Source::WebSearch);
    assert_eq!(
        results[0].citations,
        [json!({"id":"one"}), json!({"id":"two"})]
    );
    assert_eq!(results[1].source, Source::ServerTool);
    assert_eq!(results[1].provider_id.as_deref(), Some("remote"));
    assert_eq!(results[1].projection(), "response");
}

#[path = "recovery.rs"]
mod recovery;
