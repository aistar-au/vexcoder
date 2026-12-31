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
