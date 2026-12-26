use super::*;
use serde_json::json;

fn assert_closed_read(mut parser: StreamParser) {
    parser
        .process(
            br#"data: {"type":"content_block_stop","index":1}

data: {"type":"message_delta","delta":{"stop_reason":"tool_use"}}

data: {"type":"message_stop"}

"#,
        )
        .unwrap();
    let frames = parser.finish().unwrap();
    let calls = frames.iter().filter(|e| {
        matches!(&e.signal,
        RuntimeSignal::ToolCallStarted { tool_name, arguments, .. }
        if tool_name == "read_file" && arguments == &json!({"path":"main.rs"}))
    });
    assert_eq!(calls.count(), 1);
    assert!(
        !frames
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallArgumentsDelta { .. }))
    );
}

#[test]
fn materialized_tool_use_waits_for_round_close() {
    let mut parser = StreamParser::new();
    let frames = parser.process(br#"event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"call_1","name":"read_file","input":{"path":"main.rs"}}}

"#).unwrap();
    assert!(
        !frames
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
    assert_closed_read(parser);
}

#[test]
fn streaming_tool_use_assembles_one_object_at_close() {
    let mut parser = StreamParser::new();
    let frames = parser.process(br#"event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"call_1","name":"read_file","input":{}}}

event: content_block_delta
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"main.rs\"}"}}

"#).unwrap();
    assert!(
        !frames
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
    assert_closed_read(parser);
}

#[test]
fn null_tool_use_id_emits_recoverable_error() {
    let mut parser = StreamParser::new();
    let frames = parser.process(br#"event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":null,"name":"read_file","input":{}}}

"#).unwrap();
    assert!(frames.iter().any(|e| matches!(&e.signal, RuntimeSignal::Error { code, recoverable, .. } if code == "provider_content_block_start_decode" && *recoverable)));
}
