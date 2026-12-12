use super::{parse, signal};
use serde_json::{Value, json};
use vexcoder::api::stream::StreamParser;

#[test]
fn message_stop_extension_is_preserved_after_null() {
    let mut parser = StreamParser::new();
    let null = parse(
        &mut parser,
        json!({"type":"message_delta","delta":{"stop_reason":null,"stop_sequence":null}}),
    );
    assert!(null.iter().all(|e| e["signal"]["type"] != "pulse_end"));
    assert_eq!(signal(&null, "stop_reason"), Value::Null);
    let extension = parse(
        &mut parser,
        json!({"type":"message_delta","delta":{"stop_reason":"extension"}}),
    );
    assert_eq!(signal(&extension, "stop_reason"), "extension");
}

#[test]
fn refusal_is_visible_without_dispatch() {
    let text = "<tool_call>run_command</tool_call>";
    let events = parse(
        &mut StreamParser::new(),
        json!({"choices":[{"index":1,"delta":{"content":null,"refusal":text}}]}),
    );
    assert!(
        events
            .iter()
            .any(|e| e["signal"]["type"] == "transcript_line" && e["signal"]["line"] == text)
    );
    assert!(
        events
            .iter()
            .all(|e| e["signal"]["type"] != "tool_call_started")
    );
}

#[test]
fn filtered_choice_is_not_a_normal_stop() {
    let events = parse(
        &mut StreamParser::new(),
        json!({"choices":[{"index":2,"finish_reason":"content_filter","delta":{}}]}),
    );
    assert_eq!(signal(&events, "finish_reason"), "content_filter");
    assert_eq!(signal(&events, "choice_index"), 2);
}

#[test]
fn detail_only_usage_keeps_every_counter() {
    let prompt = json!({"cached_tokens":0,"audio_tokens":1});
    let completion = json!({"reasoning_tokens":3,"audio_tokens":0,"accepted_prediction_tokens":2,"rejected_prediction_tokens":1});
    let events = parse(
        &mut StreamParser::new(),
        json!({"choices":[],"usage":{"prompt_tokens_details":prompt,"completion_tokens_details":completion}}),
    );
    let usage = &events.last().unwrap()["signal"]["usage"];
    assert_eq!(usage["prompt_tokens_details"], prompt);
    assert_eq!(usage["completion_tokens_details"], completion);
}

#[test]
fn model_only_chunk_does_not_invent_an_id() {
    let events = parse(
        &mut StreamParser::new(),
        json!({"model":"small","choices":[{"index":0,"delta":{"role":"assistant"}}]}),
    );
    assert_eq!(signal(&events, "model"), "small");
    assert_eq!(signal(&events, "response_id"), Value::Null);
}
