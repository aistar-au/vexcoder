use vexcoder::api::stream::StreamParser;
use vexcoder::runtime::RuntimeSignal;
use vexcoder::state::StreamBlock;

#[test]
fn messages_v1_parses_full_message_lifecycle_and_usage() {
    let mut parser = StreamParser::new();
    let events = parser.process(br#"event: message_start
data: {"type":"message_start","message":{"id":"msg_01","type":"message","role":"assistant","content":[],"model":"local-model","stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":25,"output_tokens":1}}}

"#).unwrap();
    assert!(matches!(
        &events[0].signal,
        RuntimeSignal::PulseStart { .. }
    ));
    assert!(
        matches!(&events[1].signal, RuntimeSignal::UsageUpdated { usage } if usage.input == 25)
    );

    let events2 = parser.process(br#"event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":15}}

"#).unwrap();
    assert!(
        matches!(&events2[0].signal, RuntimeSignal::UsageUpdated { usage } if usage.output == 15)
    );
}

#[test]
fn text_block_lifecycle_and_fragmented_input_reassemble() {
    let mut parser = StreamParser::new();
    let start_events = parser
        .process(
            br#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

"#,
        )
        .unwrap();
    assert!(matches!(
        &start_events[1].signal,
        RuntimeSignal::TranscriptBlockStart {
            index: 0,
            block: StreamBlock::FinalText { .. }
        }
    ));

    let stop_events = parser
        .process(
            b"event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        )
        .unwrap();
    assert!(matches!(
        &stop_events[0].signal,
        RuntimeSignal::TranscriptBlockComplete { index: 0 }
    ));

    let mut p2 = StreamParser::new();
    assert!(
        p2.process(b"event: content_block_delta\ndata: {\"type\":\"content")
            .unwrap()
            .is_empty()
    );
    let mut events = p2
        .process(
            b"_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}\n\n",
        )
        .unwrap();
    events.extend(p2.finish().unwrap());
    assert!(
        matches!(&events[2].signal, RuntimeSignal::TranscriptBlockDelta { index: 0, delta } if delta == "Hi")
    );
}

#[test]
fn invalid_json_terminates_and_tool_fragments_wait_for_close() {
    let mut parser = StreamParser::new();
    let err = parser
        .process(b"event: message_start\ndata: {invalid json}\n\n")
        .unwrap_err();
    assert!(err.to_string().starts_with("sse_parse_error"));

    let mut p2 = StreamParser::new();
    let start = p2.process(b"event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_123\",\"name\":\"write_file\"}}\n\n").unwrap();
    assert!(
        !start
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
    let delta = p2.process(b"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"src/\"}}\n\n").unwrap();
    assert!(
        !delta
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
    p2.process(br#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"main.rs\",\"content\":\"ok\"}"}}

data: {"type":"content_block_stop","index":1}

data: {"type":"message_delta","delta":{"stop_reason":"tool_use"}}

data: {"type":"message_stop"}

"#).unwrap();
    let end = p2.finish().unwrap();
    assert!(end.iter().any(|e| matches!(&e.signal,RuntimeSignal::ToolCallStarted{tool_name,arguments,..}
        if tool_name == "write_file" && arguments == &serde_json::json!({"path":"src/main.rs","content":"ok"}))));
}

#[test]
fn chat_compat_releases_one_call_at_done_and_discards_trailing_data() {
    let mut parser = StreamParser::new();
    let events1 = parser.process(br#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"content":"Reading file now. "},"finish_reason":null}]}

"#).unwrap();
    let events2 = parser.process(br#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"cal.rs\"}"}}]},"finish_reason":"tool_calls"}]}

"#).unwrap();
    assert!(!events2.iter().any(|e| matches!(&e.signal, RuntimeSignal::ToolCallStarted { tool_name, .. } if tool_name == "read_file")));

    parser.process(b"data: [DONE]\n\n").unwrap();
    let events3 = parser.process(br#"data: {"id":"msg2","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":"World"},"finish_reason":null}]}

"#).unwrap();
    assert!(events3.is_empty());
    let end = parser.finish().unwrap();
    let text: String = events1
        .iter()
        .chain(&events2)
        .chain(&end)
        .filter_map(|e| match &e.signal {
            RuntimeSignal::TranscriptBlockDelta { delta, .. } => Some(delta.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Reading file now. ");
    let calls = end.iter().filter(|e| {
        matches!(&e.signal,
        RuntimeSignal::ToolCallStarted { tool_name, arguments, .. }
        if tool_name == "read_file" && arguments["path"] == "cal.rs")
    });
    assert_eq!(calls.count(), 1);
}

#[test]
fn sse_protocol_id_retry_and_edge_case_fields() {
    let mut parser = StreamParser::new();
    parser.process(b"id: evt-42\n\n").unwrap();
    assert_eq!(parser.last_frame_id(), Some("evt-42"));
    parser.process(b"id: second\n\n").unwrap();
    assert_eq!(parser.last_frame_id(), Some("second"));

    parser.process(b"retry: 3000\n\n").unwrap();
    assert_eq!(parser.reconnect_delay_ms(), Some(3000));

    parser.process(b"retry: abc\n\n").unwrap();
    assert_eq!(
        parser.reconnect_delay_ms(),
        Some(3000),
        "non-decimal retry must be ignored"
    );

    assert!(
        parser
            .process(b"custom-field: ignored\ndata: {\"type\":\"ping\"}\n\n")
            .is_ok()
    );

    parser.process(b"id: stored\n\n").unwrap();
    parser.process(b"id\n\n").unwrap();
    assert_eq!(
        parser.last_frame_id(),
        Some(""),
        "bare id must clear last event id"
    );

    parser.process(b"id: valid\n\n").unwrap();
    parser.process(b"id: bad\x00id\n\n").unwrap();
    assert_eq!(
        parser.last_frame_id(),
        Some("valid"),
        "nul in id must be ignored"
    );
}
