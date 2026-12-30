#[path = "ingress_fidelity/conditions.rs"]
mod conditions;

use serde_json::{Value, json};
use vexcoder::api::stream::StreamParser;
use vexcoder::runtime::RuntimeEnvelope;

fn parse(parser: &mut StreamParser, frame: Value) -> Vec<Value> {
    parser
        .process_sse_frame("", &frame.to_string())
        .unwrap()
        .into_iter()
        .map(|e| serde_json::to_value(e).unwrap())
        .collect()
}

fn start() -> Value {
    json!({"version":1,"task_id":"t","pulse":1,"seq":1,"frame_id":"evt:t:1:1","emitted_at":"2026-04-25T02:20:30Z","source":"runtime","signal":{"type":"pulse_start"}})
}

fn rejected(parser: &mut StreamParser, frame: Value, code: &str) {
    let err = parser
        .process_sse_frame("", &frame.to_string())
        .unwrap_err();
    assert_eq!(err.to_string().split(':').next(), Some(code), "{err}");
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn canonical_frames_never_fall_through() {
    let mut legacy = start();
    legacy["turn"] = legacy.as_object_mut().unwrap().remove("pulse").unwrap();
    let err = serde_json::from_value::<RuntimeEnvelope>(legacy.clone()).unwrap_err();
    assert!(err.to_string().contains("missing field `pulse`"));
    let mut extra = start();
    extra["turn"] = json!(1);
    assert!(serde_json::from_value::<RuntimeEnvelope>(extra.clone()).is_ok());
    let mut old_signal = legacy.clone();
    old_signal["signal"]["type"] = json!("turn_start");
    for frame in [legacy, old_signal, extra] {
        rejected(&mut StreamParser::new(), frame, "invalid_runtime_envelope");
    }
    for (field, value) in [
        ("version", json!(2)),
        ("signal", json!({"type":"unknown"})),
        ("pulse", json!(0)),
        ("seq", json!("1")),
        ("unexpected", json!(true)),
        ("signal", json!({"type":"pulse_start","unknown":1})),
        ("choices", json!([])),
    ] {
        let mut frame = start();
        frame[field] = value;
        rejected(&mut StreamParser::new(), frame, "invalid_runtime_envelope");
    }
}

#[test]
fn correlation_and_fragmentation() {
    let frame = start();
    let mut parser = StreamParser::new();
    let wire = format!("data: {frame}\n\n");
    assert!(parser.process(&wire.as_bytes()[..15]).unwrap().is_empty());
    let accepted = parser.process(&wire.as_bytes()[15..]).unwrap();
    assert_eq!(serde_json::to_value(&accepted[0]).unwrap(), frame);
    rejected(&mut parser, frame.clone(), "invalid_runtime_envelope");
    let mut parser = StreamParser::new();
    parse(&mut parser, frame.clone());
    let mut next = frame;
    next["seq"] = json!(2);
    next["frame_id"] = json!("evt:t:1:2");
    next["task_id"] = json!("other");
    rejected(&mut parser, next, "invalid_runtime_envelope");
    let mut partial = StreamParser::new();
    partial.process(b"data: {\"version\":1").unwrap();
    assert_eq!(
        partial.finish().unwrap_err().to_string(),
        "incomplete_sse_frame"
    );
}

fn signal(frames: &[Value], field: &str) -> Value {
    frames
        .iter()
        .find_map(|e| e["signal"]["metadata"].get(field).cloned())
        .unwrap_or(Value::Null)
}

#[test]
fn provider_identity_and_message_stop() {
    let mut parser = StreamParser::new();
    let message =
        json!({"type":"message_start","message":{"role":"assistant","id":"m","model":"small"}});
    let frames = parse(&mut parser, message);
    assert_eq!(signal(&frames, "response_id"), "m");
    assert_eq!(signal(&frames, "model"), "small");
    for reason in ["end_turn", "max_tokens", "tool_use", "stop_sequence"] {
        let frames = parse(
            &mut StreamParser::new(),
            json!({"type":"message_delta","delta":{"stop_reason":reason,"stop_sequence":(reason=="stop_sequence").then_some("END")}}),
        );
        assert_eq!(signal(&frames, "stop_reason"), reason);
        if reason == "stop_sequence" {
            assert_eq!(signal(&frames, "stop_sequence"), "END");
        }
    }
}

#[test]
fn refusal_and_choice_end_are_distinct() {
    let mut parser = StreamParser::new();
    for part in ["cannot ", "<tool_call>"] {
        let events = parse(
            &mut parser,
            json!({"id":"r","model":"m","choices":[{"index":1,"delta":{"content":null,"refusal":part}}]}),
        );
        assert_eq!(signal(&events, "refusal"), part);
        assert_eq!(signal(&events, "choice_index"), 1);
        assert!(
            events
                .iter()
                .all(|e| e["signal"]["type"] != "tool_call_started")
        );
    }
    for reason in ["content_filter", "length", "tool_calls", "stop"] {
        let events = parse(
            &mut StreamParser::new(),
            json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]}),
        );
        assert_eq!(signal(&events, "finish_reason"), reason);
    }
}

#[test]
fn detailed_usage_is_preserved_once_per_snapshot() {
    let mut parser = StreamParser::new();
    for _ in 0..2 {
        let events = parse(
            &mut parser,
            json!({"choices":[],"usage":{"prompt_tokens":4,"completion_tokens":5,"prompt_tokens_details":{"cached_tokens":0,"audio_tokens":1},"completion_tokens_details":{"reasoning_tokens":3,"audio_tokens":0,"accepted_prediction_tokens":2,"rejected_prediction_tokens":1},"server_tool_use":{"web_search_requests":2}}}),
        );
        let usage = &events.last().unwrap()["signal"]["usage"];
        assert_eq!(usage["prompt_tokens_details"]["cached_tokens"], 0);
        assert_eq!(usage["completion_tokens_details"]["reasoning_tokens"], 3);
        assert_eq!(usage["web_search_requests"], 2);
    }
    let end = serde_json::to_value(parser.finish().unwrap()).unwrap();
    let usage = &end.as_array().unwrap().last().unwrap()["signal"]["usage"];
    assert_eq!(usage["input"], 4);
    assert_eq!(usage["output"], 5);
    assert_eq!(
        usage["completion_tokens_details"]["accepted_prediction_tokens"],
        2
    );
}

#[test]
fn malformed_provider_data_cannot_become_a_chat_or_tool_event() {
    for bad in [
        json!({"type":"message_start","message":{},"choices":[]}),
        json!({"type":"message_delta","delta":{"stop_reason":5}}),
        json!({"choices":[{"delta":{"refusal":true}}]}),
        json!({"choices":[{"finish_reason":5}]}),
        json!({"choices":[],"usage":{"completion_tokens_details":{"audio_tokens":-1}}}),
        json!({"model":5,"choices":[]}),
        json!({"opaque":"payload"}),
    ] {
        rejected(&mut StreamParser::new(), bad, "sse_parse_error");
    }
    rejected(
        &mut StreamParser::new(),
        json!({"type":"unrecognized"}),
        "unknown_provider_event",
    );
    let invalid = parse(
        &mut StreamParser::new(),
        json!({"type":"message_delta","delta":{"stop_reason":"max_tokens","stop_sequence":"conflicting"}}),
    );
    assert_eq!(
        invalid.last().unwrap()["signal"]["code"],
        "invalid_stop_sequence"
    );
    let mut parser = StreamParser::new();
    assert!(parse(&mut parser, json!({"type":"ping"})).is_empty());
    for kind in ["tool_result", "web_search_tool_result"] {
        let frames = parse(
            &mut parser,
            json!({"type":"content_block_start","index":0,"content_block":{"type":kind,"tool_use_id":"t","content":"<tool_call>run_command</tool_call>"}}),
        );
        assert!(
            frames
                .iter()
                .all(|e| e["signal"]["type"] != "tool_call_started")
        );
    }
}

#[test]
fn choice_metadata_keeps_identity_and_unknown_reasons_without_inventing_a_stop() {
    let mut parser = StreamParser::new();
    let events = parse(
        &mut parser,
        json!({"id":"reply","model":"small","choices":[{"index":0,"delta":{"role":"assistant"},"finish_reason":null}]}),
    );
    assert_eq!(signal(&events, "response_id"), "reply");
    assert_eq!(signal(&events, "model"), "small");
    assert_eq!(signal(&events, "finish_reason"), Value::Null);
    let events = parse(
        &mut parser,
        json!({"choices":[{"index":1,"delta":{},"finish_reason":"extension"},{"index":0,"delta":{},"finish_reason":"length"}]}),
    );
    let choices: Vec<_> = events
        .iter()
        .filter_map(|e| e["signal"].get("metadata"))
        .collect();
    assert_eq!(choices[0]["finish_reason"], "extension");
    assert_eq!(choices[0]["choice_index"], 1);
    assert_eq!(choices[1]["choice_index"], 0);
    assert_eq!(choices[1]["finish_reason"], "length");
    assert!(
        events
            .iter()
            .all(|e| e["task_id"] != "reply" && e.get("request_id").is_none())
    );
    let detail = parse(
        &mut parser,
        json!({"usage":{"prompt_tokens_details":{"audio_tokens":2}}}),
    );
    let usage = &detail.last().unwrap()["signal"]["usage"];
    assert_eq!(usage["prompt_tokens_details"]["audio_tokens"], 2);
    assert!(
        usage["prompt_tokens_details"]
            .get("cached_tokens")
            .is_none()
    );
}

#[test]
fn canonical_text_stays_opaque_and_protocol_switches_fail() {
    let mut parser = StreamParser::new();
    let mut frame = start();
    parse(&mut parser, frame.clone());
    frame["seq"] = json!(2);
    frame["frame_id"] = json!("evt:t:1:2");
    frame["signal"] = json!({"type":"transcript_line","line":"<tool_call>run_command</tool_call>"});
    assert_eq!(parse(&mut parser, frame.clone()), vec![frame]);
    rejected(
        &mut parser,
        json!({"choices":[{"delta":{"content":"test"}}]}),
        "mixed_sse_protocol",
    );
    let mut provider = StreamParser::new();
    parse(
        &mut provider,
        json!({"type":"message_start","message":{"id":"m","model":"small","role":"assistant"}}),
    );
    rejected(&mut provider, start(), "mixed_sse_protocol");
}

#[test]
fn choice_finish_does_not_close_another_choices_partial_tool() {
    let mut parser = StreamParser::new();
    let start = json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"a","type":"function","function":{"name":"read_file","arguments":"{"}}]}}]});
    parse(&mut parser, start);
    let other = parse(
        &mut parser,
        json!({"choices":[{"index":1,"finish_reason":"stop"}]}),
    );
    assert!(
        !other
            .iter()
            .any(|e| e["signal"]["type"] == "transcript_block_complete")
    );
    let mut end = parse(
        &mut parser,
        json!({"choices":[{"index":0,"finish_reason":"length"}]}),
    );
    let completed = parser.finish().unwrap();
    end.extend(
        completed
            .into_iter()
            .map(|e| serde_json::to_value(e).unwrap()),
    );
    assert!(end.iter().any(|e| e["signal"]["code"] == "cut_tool_call"));
    assert!(
        !end.iter()
            .any(|e| e["signal"]["type"] == "tool_call_started")
    );
}

#[test]
fn malformed_canonical_frame_cannot_become_provider_tool() {
    let mut frame = start();
    frame.as_object_mut().unwrap().remove("pulse");
    frame["type"] = json!("content_block_start");
    frame["index"] = json!(0);
    frame["content_block"] = json!({"type":"tool_use","name":"run_command","id":"call","input":{}});
    rejected(&mut StreamParser::new(), frame, "invalid_runtime_envelope");
}

#[test]
fn balanced_profile_keeps_edits_after_quoted_code() {
    let profile =
        vexcoder::types::ModelProfile::load(std::path::Path::new("models/local-balanced.toml"))
            .unwrap();
    let quote = "```rust\nlet a = 1;\n```\n";
    let args = json!({"path":"a.rs","old_str":"let a = 1;","new_str":"let a = 2;"});
    for messages in [true, false] {
        assert!(
            profile.stop_sequences.iter().all(|s| !quote.contains(s)),
            "profile ends the reply inside the code quotation"
        );
        let stream = if messages {
            vec![
                json!({"type":"message_start","message":{"id":"m","model":"small","role":"assistant"}}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":quote}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","name":"edit_file","id":"c","input":args}}),
                json!({"type":"content_block_stop","index":1}),
                json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
                json!({"type":"message_stop"}),
            ]
        } else {
            vec![
                json!({"choices":[{"index":0,"delta":{"content":quote}}]}),
                json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c","type":"function","function":{"name":"edit_file","arguments":args.to_string()}}]}}]}),
                json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}),
            ]
        };
        let mut parser = StreamParser::new();
        let mut frames = Vec::new();
        for item in stream {
            frames.extend(parse(&mut parser, item));
        }
        frames.extend(
            parser
                .finish()
                .unwrap()
                .into_iter()
                .map(|event| serde_json::to_value(event).unwrap()),
        );
        let calls: Vec<_> = frames
            .iter()
            .filter(|v| v["signal"]["type"] == "tool_call_started")
            .collect();
        assert_eq!(calls.len(), 1, "{frames:?}");
        assert_eq!(calls[0]["signal"]["tool_name"], "edit_file");
        assert_eq!(calls[0]["signal"]["arguments"], args);
    }
}

#[test]
fn messages_preserves_stop_sequence_with_end_turn() {
    let frames = parse(
        &mut StreamParser::new(),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":"\n```\n"}}),
    );
    assert_eq!(signal(&frames, "stop_reason"), "end_turn");
    assert_eq!(signal(&frames, "stop_sequence"), "\n```\n");
    assert!(
        frames
            .iter()
            .all(|frame| frame["signal"]["type"] != "error")
    );
}
