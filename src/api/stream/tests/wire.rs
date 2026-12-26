use super::*;
use serde_json::{Value, json};

fn frame(pulse: u32, seq: u64, signal: Value) -> Value {
    json!({"version":1,"task_id":"task:a","pulse":pulse,"seq":seq,
        "frame_id":format!("evt:task:a:{pulse}:{seq}"),"emitted_at":"2026-04-25T02:20:30Z",
        "source":"runtime","signal":signal})
}

fn start() -> Value {
    frame(1, 1, json!({"type":"pulse_start"}))
}

fn end() -> Value {
    json!({"type":"pulse_end","status":"completed","changed_files":[]})
}

fn accept(parser: &mut StreamParser, frame: &Value) {
    let out = parser.process_sse_frame("", &frame.to_string()).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(serde_json::to_value(&out[0]).unwrap(), *frame);
}

fn reject(parser: &mut StreamParser, frame: &Value) {
    let error = parser
        .process_sse_frame("", &frame.to_string())
        .unwrap_err();
    assert!(
        error.to_string().starts_with("invalid_runtime_envelope"),
        "{error}"
    );
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn blocks_require_distinct_ordered_starts_and_close_once() {
    let open = json!({"type":"transcript_block_start","index":0,"block":{"type":"final_text","content":""}});
    let delta = json!({"type":"transcript_block_delta","index":0,"delta":"text"});
    let close = json!({"type":"transcript_block_complete","index":0});
    let mut parser = StreamParser::new();
    accept(&mut parser, &start());
    let before = parser.checkpoint().unwrap();
    reject(
        &mut StreamParser::resume(before.clone()),
        &frame(1, 2, delta.clone()),
    );
    reject(
        &mut StreamParser::resume(before),
        &frame(2, 1, json!({"type":"pulse_start"})),
    );
    accept(&mut parser, &frame(1, 2, open.clone()));
    for signal in [open.clone(), end()] {
        reject(
            &mut StreamParser::resume(parser.checkpoint().unwrap()),
            &frame(1, 3, signal),
        );
    }
    accept(&mut parser, &frame(1, 3, delta.clone()));
    accept(&mut parser, &frame(1, 4, close.clone()));
    for signal in [delta, close.clone(), open.clone()] {
        reject(
            &mut StreamParser::resume(parser.checkpoint().unwrap()),
            &frame(1, 5, signal),
        );
    }
    accept(&mut parser, &frame(1, 5, end()));
    reject(
        &mut StreamParser::resume(parser.checkpoint().unwrap()),
        &frame(1, 6, end()),
    );
    reject(
        &mut StreamParser::resume(parser.checkpoint().unwrap()),
        &frame(3, 1, json!({"type":"pulse_start"})),
    );
    accept(&mut parser, &frame(2, 1, json!({"type":"pulse_start"})));
    accept(&mut parser, &frame(2, 2, open));
    accept(&mut parser, &frame(2, 3, close));
    accept(&mut parser, &frame(2, 4, end()));
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn call_parent_status_and_fragment_assembly_survive_resume() {
    let id = "tx_1_0001";
    let start_call = json!({"type":"tool_call_started","tool_call_id":id,"tool_name":"read_file",
        "arguments":{},"status":"pending","started_at":"2026-04-25T02:20:30Z"});
    let result = json!({"type":"tool_call_completed","tool_call_id":id,"status":"complete",
        "completed_at":"2026-04-25T02:20:31Z","output":"ok"});
    let child = |seq, signal| {
        let mut value = frame(1, seq, signal);
        value["parent_frame_id"] = json!("evt:task:a:1:2");
        value
    };
    let fragment = |text: &str| {
        json!({"type":"tool_call_arguments_delta","tool_call_id":id,
        "status":"pending","delta":text,"invalid_json":false})
    };
    let mut parser = StreamParser::new();
    accept(&mut parser, &start());
    reject(
        &mut StreamParser::resume(parser.checkpoint().unwrap()),
        &frame(1, 2, result.clone()),
    );
    accept(&mut parser, &frame(1, 2, start_call.clone()));
    for parent in [
        "evt:task:a:1:1",
        "evt:task:a:1:4",
        "evt:task:a:2:2",
        "evt:other:1:2",
    ] {
        let mut wrong = child(3, result.clone());
        wrong["parent_frame_id"] = json!(parent);
        reject(
            &mut StreamParser::resume(parser.checkpoint().unwrap()),
            &wrong,
        );
    }
    for invalid in [r#"{"a":1,"\u0061":2}"#, "[]", "{"] {
        let mut parser = StreamParser::resume(parser.checkpoint().unwrap());
        accept(&mut parser, &child(3, fragment(invalid)));
        reject(&mut parser, &child(4, result.clone()));
    }
    accept(&mut parser, &child(3, fragment("{")));
    let mut parser = StreamParser::resume(parser.checkpoint().unwrap());
    accept(&mut parser, &child(4, fragment(r#""path":"a.rs"}"#)));
    let status = json!({"type":"tool_call_status_updated","tool_call_id":id,"status":"executing"});
    accept(&mut parser, &child(5, status.clone()));
    reject(
        &mut StreamParser::resume(parser.checkpoint().unwrap()),
        &child(6, status),
    );
    accept(&mut parser, &child(6, result.clone()));
    reject(
        &mut StreamParser::resume(parser.checkpoint().unwrap()),
        &child(7, result),
    );
    reject(
        &mut StreamParser::resume(parser.checkpoint().unwrap()),
        &frame(1, 7, start_call),
    );
    accept(&mut parser, &frame(1, 7, end()));
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn record_limits_count_one_record_and_preserve_valid_prefix() {
    let mut bytes = b"data: ".to_vec();
    let ping = br#"{"type":"ping"}"#;
    bytes.resize(MAX_SSE_BUFFER_BYTES - ping.len(), b' ');
    bytes.extend(ping);
    bytes.extend(b"\r\n\r\n");
    bytes.extend_from_within(..);
    let mut parser = StreamParser::new();
    assert!(parser.process(&bytes).unwrap().is_empty());
    assert!(parser.finish().unwrap().is_empty());
    let mut bytes = format!("data: {}\n\n", start()).into_bytes();
    bytes.extend(std::iter::repeat_n(b'x', MAX_SSE_BUFFER_BYTES + 1));
    let mut parser = StreamParser::new();
    assert_eq!(parser.process(&bytes).unwrap().len(), 1);
    assert!(
        parser
            .finish()
            .unwrap_err()
            .to_string()
            .starts_with("sse_buffer_overflow")
    );
    assert!(parser.finish().unwrap().is_empty());
    let mut big = start();
    big["signal"]["input"] = json!("x".repeat(crate::wire::MAX_FRAME_BYTES));
    reject(&mut StreamParser::new(), &big);
}

#[test]
fn rejected_frames_never_install_a_resume_point() {
    for bad in [
        r#"{"seq":1,"seq":2}"#,
        r#"{"choices":[],"detail":{"task_id":"t"},"pulse":1}"#,
    ] {
        let mut parser = StreamParser::new();
        let bytes = format!("id: rejected\nretry: 1\ndata: {bad}\n\n");
        assert!(parser.process(bytes.as_bytes()).is_err());
        assert!(parser.checkpoint().is_none());
        assert_eq!(parser.last_frame_id(), None);
        assert_eq!(parser.reconnect_delay_ms(), None);
    }
    let mut parser = StreamParser::new();
    let ok = br#"data: {"choices":[],"detail":{"task_id":"nested"}}

"#;
    assert!(parser.process(ok).is_ok());
    assert!(parser.process_sse_frame("", &start().to_string()).is_err());
    assert!(parser.checkpoint().is_none());
    let mut parser = StreamParser::new();
    accept(&mut parser, &start());
    assert!(
        parser
            .finish()
            .unwrap_err()
            .to_string()
            .contains("missing pulse_end")
    );
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn invalid_utf8_and_provider_errors_do_not_reenter_the_parser() {
    let mut parser = StreamParser::new();
    assert!(parser.process(b"data: \xf0\x9f\n\n").is_err());
    assert!(parser.finish().unwrap().is_empty());
    let mut parser = StreamParser::new();
    let frames = parser
        .process(
            br#"data: {"type":"error","error":{"type":"provider_error","message":"stopped"}}

data: {"type":"ping"}

"#,
        )
        .unwrap();
    assert!(frames.iter().any(
        |frame| matches!(&frame.signal,RuntimeSignal::Error{code,..} if code == "provider_error")
    ));
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn decoder_errors_distinguish_syntax_duplicates_schema_and_order() {
    use crate::api::stream::StreamError;
    let failure = |text: &str| {
        StreamParser::new()
            .process_sse_frame("", text)
            .unwrap_err()
            .downcast::<StreamError>()
            .unwrap()
    };
    assert!(matches!(failure("{"), StreamError::Json(_)));
    assert!(matches!(
        failure(r#"{"signal":1,"signal":2}"#),
        StreamError::DuplicateKey(_)
    ));
    let mut bad_date = start();
    bad_date["emitted_at"] = json!("invalid");
    let err = failure(&bad_date.to_string());
    assert!(matches!(err, StreamError::Schema(_)));
    assert!(err.to_string().contains("$.emitted_at"));
    assert!(matches!(
        failure(&frame(1, 2, end()).to_string()),
        StreamError::Order(_)
    ));
}
