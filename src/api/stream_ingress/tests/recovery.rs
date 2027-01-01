use super::*;

// Compare the dispatch boundary. Chat attaches later identity fields to
// fragments. Messages has a separate event for the repeated open block.
pub(super) async fn recovery_parity() {
    use crate::runtime::json_handoff::CallRecovery;
    use ModelProtocol::{ChatCompat, MessagesV1};
    let first = json!({"type":"message_start","message":{"id":"m","model":"test","role":"assistant","content":[]}});
    let open = |i, id: &str| json!({"type":"content_block_start","index":i,"content_block":{"type":"tool_use","id":id,"name":"read_file","input":{}}});
    let part = |i, s: &str| json!({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":s}});
    let close = |i| json!({"type":"content_block_stop","index":i});
    let message = |mut events: Vec<Value>, reason: Option<&str>| {
        events.insert(0, first.clone());
        if let Some(stop) = reason {
            events.push(json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":3}}));
            events.push(json!({"type":"message_stop"}));
        }
        sse(&events)
    };
    let start = |i, id: &str| json!({"index":i,"id":id,"type":"function","function":{"name":"read_file","arguments":"{"}});
    let tail = |i, s: &str| json!({"index":i,"function":{"arguments":s}});
    let chat = |events: Vec<Value>, reason: Option<&str>| {
        let mut chunks: Vec<_> = events
            .into_iter()
            .map(|d| json!({"choices":[{"index":0,"delta":d}]}))
            .collect();
        if let Some(stop) = reason {
            chunks.push(json!({"choices":[{"index":0,"delta":{},"finish_reason":stop}]}));
        }
        sse(&chunks)
    };
    let a = "\"path\":\"a\"}";
    let b = "\"path\":\"b\"}";
    let complete = Some("tool_use");
    let finish = Some("tool_calls");
    let inside_frame = |mut stream: String| {
        assert_eq!(stream.pop(), Some('\n'));
        stream
    };
    let cases = [
        (
            "same open identity",
            message(
                vec![
                    open(0, "a"),
                    part(0, "{"),
                    open(0, "a"),
                    part(0, a),
                    close(0),
                ],
                complete,
            ),
            chat(
                vec![
                    json!({"tool_calls":[start(0,"a")]}),
                    json!({"tool_calls":[{"index":0,"id":"a","function":{"name":"read_file","arguments":a}}]}),
                ],
                finish,
            ),
            vec!["a"],
            None,
            None,
        ),
        (
            "output limit inside a call",
            message(
                vec![open(0, "a"), part(0, "{"), close(0)],
                Some("max_tokens"),
            ),
            chat(vec![json!({"tool_calls":[start(0,"a")]})], Some("length")),
            vec![],
            Some("cut_tool_call"),
            Some(CallRecovery::Cut {
                edit: false,
                rename: None,
            }),
        ),
        (
            "output limit inside text",
            message(
                vec![
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                    json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"partial"}}),
                    close(0),
                ],
                Some("max_tokens"),
            ),
            chat(vec![json!({"content":"partial"})], Some("length")),
            vec![],
            Some("incomplete_response"),
            Some(CallRecovery::TextLimit),
        ),
        (
            "transport ends inside the argument frame",
            inside_frame(message(vec![open(0, "a"), part(0, "{")], None)),
            inside_frame(chat(vec![json!({"tool_calls":[start(0,"a")]})], None)),
            vec![],
            Some("incomplete_sse_frame"),
            None,
        ),
        (
            "transport ends between argument fragments",
            message(vec![open(0, "a"), part(0, "{")], None),
            chat(vec![json!({"tool_calls":[start(0,"a")]})], None),
            vec![],
            Some("incomplete_response"),
            None,
        ),
        (
            "duplicate argument in a finished reply",
            message(
                vec![
                    open(0, "a"),
                    part(0, r#"{"path":"a","path":"b"}"#),
                    close(0),
                ],
                complete,
            ),
            chat(
                vec![
                    json!({"tool_calls":[start(0,"a")]}),
                    json!({"tool_calls":[tail(0,r#""path":"a","path":"b"}"#)]}),
                ],
                finish,
            ),
            vec![],
            Some("incomplete_tool_arguments"),
            None,
        ),
        (
            "complete arguments without a final reply",
            message(vec![open(0, "a"), part(0, "{"), part(0, a)], None),
            chat(
                vec![
                    json!({"tool_calls":[start(0,"a")]}),
                    json!({"tool_calls":[tail(0,a)]}),
                ],
                None,
            ),
            vec![],
            Some("incomplete_response"),
            None,
        ),
        (
            "two interleaved calls",
            message(
                vec![
                    open(0, "a"),
                    part(0, "{"),
                    open(1, "b"),
                    part(1, "{"),
                    part(1, b),
                    close(1),
                    part(0, a),
                    close(0),
                ],
                complete,
            ),
            chat(
                vec![
                    json!({"tool_calls":[start(0,"a"),start(1,"b")]}),
                    json!({"tool_calls":[tail(1,b),tail(0,a)]}),
                ],
                finish,
            ),
            vec!["a", "b"],
            None,
            None,
        ),
    ];
    for (case, messages, chat, paths, code, recovery) in cases {
        for (api, wire) in [(MessagesV1, messages), (ChatCompat, chat)] {
            let (frames, error) = capture_stream(api, wire, false, false).await;
            let calls: Vec<_> = frames
                .iter()
                .filter_map(|frame| match &frame.signal {
                    RuntimeSignal::ToolCallStarted {
                        arguments,
                        tool_name,
                        ..
                    } => {
                        assert_eq!(tool_name, "read_file");
                        Some(arguments["path"].as_str().unwrap())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(calls, paths, "{case} {api:?}");
            let actual = if let Some(error) = &error {
                assert!(frames.iter().all(|f| !matches!(
                    f.signal,
                    RuntimeSignal::PulseEnd { .. } | RuntimeSignal::Error { .. }
                )));
                Some(error.as_str())
            } else {
                match &frames.last().unwrap().signal {
                    RuntimeSignal::PulseEnd { .. } => None,
                    RuntimeSignal::Error { code, .. } => Some(code.as_str()),
                    other => panic!("{case} {api:?}: {other:?}"),
                }
            };
            assert_eq!(actual, code, "{case} {api:?}");
            let chosen: Vec<_> = frames.iter().filter_map(|f| f.recovery.as_ref()).collect();
            assert_eq!(
                chosen,
                recovery.iter().collect::<Vec<_>>(),
                "{case} {api:?}"
            );
        }
    }
}

#[tokio::test]
async fn interrupted_edit_file_dispatches_nothing_on_messages() {
    interrupted_edit(ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn interrupted_edit_file_dispatches_nothing_on_chat() {
    interrupted_edit(ModelProtocol::ChatCompat).await;
}

async fn interrupted_edit(api: ModelProtocol) {
    use crate::runtime::json_handoff::CallRecovery;
    let fields = r#"{"path":"a.rs","old_str":"let a=0;","new_str":"let b"#;
    let wire = match api {
        ModelProtocol::MessagesV1 => sse(&[
            json!({"type":"message_start","message":{"id":"m","model":"test","role":"assistant","content":[]}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"edit","name":"edit_file","input":{}}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":fields}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":3}}),
            json!({"type":"message_stop"}),
        ]),
        ModelProtocol::ChatCompat => sse(&[
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"edit","type":"function","function":{"name":"edit_file","arguments":"{"}}]}}]}),
            json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":&fields[1..]}}]}}]}),
            json!({"choices":[{"index":0,"delta":{},"finish_reason":"length"}]}),
        ]),
    };
    let frames = crate::test_support::PARITY_INPUT
        .scope(
            (41, "2026-05-12T00:00:00.000Z".parse().unwrap()),
            capture(api, wire, false, false),
        )
        .await;
    assert!(
        !frames
            .iter()
            .any(|f| matches!(f.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
    assert!(
        matches!(&frames.last().unwrap().signal, RuntimeSignal::Error {code, ..} if code=="cut_tool_call")
    );
    let chosen: Vec<_> = frames.iter().filter_map(|f| f.recovery.as_ref()).collect();
    assert_eq!(
        chosen,
        [&CallRecovery::Cut {
            edit: true,
            rename: Some(("a.rs".into(), "let a=0;".into())),
        }]
    );
}
