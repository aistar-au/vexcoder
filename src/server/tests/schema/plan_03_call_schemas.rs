//! Serve deterministic recorded protocol shapes over loopback. No model process.
use super::*;
mod fixture;
mod git;
mod pairs;
mod patch;
use fixture::{OUTPUT, capture};
const ID: &str = "toolu_tagged_text_native";
const ARGS: &str = r#"{"path":"a.rs","limit":2}"#;
const XML: &str =
    "<function=read_file><parameter=path>a.rs</parameter><parameter=limit>2</parameter></function>";
const JSON: &str =
    r#"<tool_call>{"name":"read_file","arguments":{"path":"a.rs","limit":2}}</tool_call>"#;

fn reply(
    protocol: ModelProtocol,
    fallback: bool,
    text: &str,
    native: Option<&str>,
    native_first: bool,
) -> String {
    let chat = protocol == ModelProtocol::ChatCompat;
    let reason = match (chat, native.is_some()) {
        (true, true) => "tool_calls",
        (true, false) => "stop",
        (false, true) => "tool_use",
        (false, false) => "end_turn",
    };
    if chat {
        let call = json!({"id":ID,"type":"function","function":{"name":"read_file","arguments":native.unwrap_or_default()}});
        if fallback {
            let mut message = json!({"role":"assistant","content":text});
            if native.is_some() {
                message["tool_calls"] = json!([call]);
            }
            return json!({"choices":[{"index":0,"message":message,"finish_reason":reason}]})
                .to_string();
        }
        let mut items = vec![];
        if !text.is_empty() {
            items.push(json!({"content":text}));
        }
        if native.is_some() {
            let mut call = call;
            call["index"] = json!(0);
            items.push(json!({"tool_calls":[call]}));
        }
        if native_first {
            items.reverse();
        }
        let mut frames = items
            .into_iter()
            .map(|delta| json!({"choices":[{"index":0,"delta":delta,"finish_reason":null}]}))
            .collect::<Vec<_>>();
        frames.push(json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]}));
        return sse(frames) + "data: [DONE]\n\n";
    }
    let mut blocks = Vec::new();
    if !text.is_empty() {
        blocks.push(json!({"type":"text","text":text}));
    }
    if let Some(input) = native {
        blocks.push(json!({"type":"tool_use","id":ID,"name":"read_file","input":serde_json::from_str::<Value>(input).unwrap()}));
    }
    if native_first {
        blocks.reverse();
    }
    if fallback {
        return json!({"type":"message","id":"m","role":"assistant","model":"m","content":blocks,"stop_reason":reason,"usage":{"input_tokens":5,"output_tokens":9}}).to_string();
    }
    let mut frames = vec![
        json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}),
    ];
    for (index, mut block) in blocks.into_iter().enumerate() {
        let delta = if block["type"] == "tool_use" {
            block.as_object_mut().unwrap().remove("input");
            json!({"type":"input_json_delta","partial_json":native.unwrap()})
        } else {
            block["text"] = json!("");
            json!({"type":"text_delta","text":text})
        };
        frames.push(json!({"type":"content_block_start","index":index,"content_block":block}));
        frames.push(json!({"type":"content_block_delta","index":index,"delta":delta}));
        frames.push(json!({"type":"content_block_stop","index":index}));
    }
    frames.push(
        json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":9}}),
    );
    frames.push(json!({"type":"message_stop"}));
    sse(frames)
}

fn sse(frames: Vec<Value>) -> String {
    frames
        .into_iter()
        .map(|item| format!("data: {item}\n\n"))
        .collect()
}

#[tokio::test]
async fn plan_03_call_schemas() {
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        for fallback in [false, true] {
            pairs::verify(api, fallback).await;
            let function = format!("<function=read_file>{ARGS}</function>");
            let wrapped = format!("<tool_call>{XML}</tool_call>");
            let different = JSON.replace("a.rs", "b.rs");
            for (text, native, first) in [
                ("", true, false),
                (XML, false, false),
                (&wrapped, false, false),
                (&function, false, false),
                (JSON, false, false),
                (&different, true, false),
                (&different, true, true),
                (JSON, true, false),
                (JSON, true, true),
            ] {
                let data = capture(
                    api,
                    fallback,
                    reply(api, fallback, text, native.then_some(ARGS), first),
                )
                .await;
                let label = format!(
                    "{api:?} fallback={fallback} native={native} first={first} text={text}"
                );
                assert_eq!(data.reads, 1, "{label}: {:?}", data.frames);
                let starts = data.signals("tool_call_started");
                let results = data.signals("tool_call_completed");
                assert_eq!(
                    (starts.len(), results.len(), data.requests.len()),
                    (1, 1, 2),
                    "{label}: {:?}",
                    data.frames
                );
                assert_eq!(starts[0]["tool_name"], "read_file");
                assert_eq!(starts[0]["arguments"], json!({"path":"a.rs","limit":2}));
                assert_eq!(starts[0]["tool_call_id"], results[0]["tool_call_id"]);
                assert_eq!(results[0]["output"], OUTPUT);
                assert_eq!(data.frames.last().unwrap()["signal"]["status"], "completed");
                let messages = data.requests[1]["messages"].as_array().unwrap();
                let assistant = messages.iter().find(|m| m["role"] == "assistant").unwrap();
                let result = messages.last().unwrap();
                if native {
                    assert_eq!(starts[0]["tool_call_id"], "tx_1_0001");
                    assert_ne!(starts[0]["tool_call_id"], ID);
                    if api == ModelProtocol::MessagesV1 {
                        let call = assistant["content"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|b| b["type"] == "tool_use")
                            .unwrap();
                        assert_eq!(call["id"], ID);
                        assert_eq!(call["input"], starts[0]["arguments"]);
                        assert_eq!(result["content"][0]["tool_use_id"], ID);
                    } else {
                        let call = &assistant["tool_calls"][0];
                        assert_eq!(call["id"], ID);
                        assert_eq!(
                            serde_json::from_str::<Value>(
                                call["function"]["arguments"].as_str().unwrap()
                            )
                            .unwrap(),
                            starts[0]["arguments"]
                        );
                        assert_eq!(result["tool_call_id"], ID);
                    }
                } else {
                    let content = &assistant["content"];
                    assert!(
                        content == text || content[0]["text"] == text,
                        "{label}: {assistant}"
                    );
                }
            }
            for (text, native) in [
                (JSON, Some(r#"{"path":"a.rs","limit":"2"}"#)),
                (JSON, Some(r#"{"path":"a.rs","file_path":"a.rs"}"#)),
                (
                    "<tool_call><function=read_file><parameter=path>a.rs</parameter></function>",
                    None,
                ),
                (
                    r#"<tool_call>{"name":"read_file","arguments":{"path":"a.rs","path":"a.rs"}}</tool_call>"#,
                    None,
                ),
                (
                    r#"<tool_call>{"name":"read_file","arguments":{"path":"a.rs"},"parameters":{"path":"a.rs"}}</tool_call>"#,
                    None,
                ),
                (
                    r#"`<function=read_file><parameter=path>a.rs</parameter></function>`"#,
                    None,
                ),
            ] {
                let data = capture(api, fallback, reply(api, fallback, text, native, false)).await;
                assert_eq!(data.reads, 0, "{api:?} {text} {native:?}");
                assert!(data.signals("approval_request").is_empty());
                assert!(data.signals("tool_call_completed").is_empty());
            }
        }
    }
}

#[tokio::test]
async fn provider_error_with_finish_never_releases_a_pending_call() {
    let api = ModelProtocol::ChatCompat;
    let pending = json!({"index":0, "id":ID, "type":"function",
        "function":{"name":"read_file","arguments":ARGS}});
    let response = sse(vec![
        json!({"choices":[{"index":0,"delta":{"tool_calls":[pending]}}]}),
        json!({"error":{"message":"failed"},"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}),
    ]) + "data: [DONE]\n\n";
    let data = capture(api, false, response).await;
    assert_eq!(data.reads, 0);
    assert_eq!(data.requests.len(), 1);
    assert!(data.signals("tool_call_started").is_empty());
    assert!(data.signals("approval_request").is_empty());
    assert_eq!(data.signals("error").len(), 1);
    assert_eq!(data.frames.last().unwrap()["signal"]["status"], "failed");
}

#[tokio::test]
async fn issue_507_provider_id_is_inbound_only() {
    for api in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        for fallback in [false, true] {
            let mut response = reply(api, fallback, "", Some(ARGS), false);
            if api == ModelProtocol::ChatCompat {
                response = response.replace(
                    r#"{"choices":"#,
                    r#"{"id":"reply","model":"small","choices":"#,
                );
                assert!(response.contains(r#""id":"reply""#));
                assert!(fallback || response.ends_with("data: [DONE]\n\n"));
            }
            let data = capture(api, fallback, response).await;
            let expected = if fallback {
                vec![(true, false), (false, false), (true, false), (false, false)]
            } else {
                vec![(true, false), (true, false)]
            };
            assert_eq!(data.attempts, expected, "{api:?} fallback={fallback}");
            let starts = data.signals("tool_call_started");
            let results = data.signals("tool_call_completed");
            assert_eq!(
                (data.reads, data.requests.len(), starts.len(), results.len()),
                (1, 2, 1, 1)
            );
            assert_eq!(starts[0]["tool_name"], "read_file");
            assert_eq!(starts[0]["arguments"], json!({"path":"a.rs","limit":2}));
            assert_eq!(starts[0]["tool_call_id"], results[0]["tool_call_id"]);
            assert_eq!(results[0]["output"], OUTPUT);
            assert_eq!(data.frames.last().unwrap()["signal"]["status"], "completed");
            let history = data.requests[1]["messages"].as_array().unwrap();
            let assistant = history.iter().find(|m| m["role"] == "assistant").unwrap();
            let result = history.last().unwrap();
            if api == ModelProtocol::MessagesV1 {
                let call = assistant["content"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|b| b["type"] == "tool_use")
                    .unwrap();
                assert_eq!(call["id"], ID);
                assert_eq!(call["input"], starts[0]["arguments"]);
                assert_eq!(result["content"][0]["tool_use_id"], ID);
            } else {
                let call = &assistant["tool_calls"][0];
                assert_eq!(call["id"], ID);
                assert_eq!(
                    serde_json::from_str::<Value>(call["function"]["arguments"].as_str().unwrap())
                        .unwrap(),
                    starts[0]["arguments"]
                );
                assert_eq!(result["tool_call_id"], ID);
            }
        }
    }
}
