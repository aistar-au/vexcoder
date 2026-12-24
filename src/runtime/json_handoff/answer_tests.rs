//! What one answer of a provider may start, and when it counts as finished.
use super::*;
use crate::api::stream::ChatCompatPayload;
use serde_json::{Value, json};

const TAGGED: &str =
    "<tool_call><function=read_file><parameter=path>a.txt</parameter></function></tool_call>";

fn normalizer() -> RuntimeEnvelopeNormalizer {
    let mut normalizer = RuntimeEnvelopeNormalizer::new("task");
    let _ = normalizer.start_pulse(1, None);
    normalizer
}

/// Runs one chat-compatible answer. The end reason is sent only when it is given.
fn chat(deltas: &[Value], reason: Option<&str>) -> Vec<RuntimeSignal> {
    let mut normalizer = normalizer();
    let mut out = Vec::new();
    let mut send = |choice: Value| {
        let payload = json!({ "id": "m", "choices": [choice] });
        out.extend(
            normalizer.normalize_chat_compat_payload(ChatCompatPayload::Chunk(
                serde_json::from_value(payload).unwrap(),
            )),
        );
    };
    for delta in deltas {
        send(json!({ "index": 0, "delta": delta }));
    }
    if let Some(reason) = reason {
        send(json!({ "index": 0, "delta": {}, "finish_reason": reason }));
    }
    out.extend(normalizer.finish_protocol_ingress_turn());
    out.into_iter().map(|item| item.signal).collect()
}

/// Runs one messages answer from its raw events.
fn messages(items: &[Value]) -> Vec<RuntimeSignal> {
    let mut normalizer = normalizer();
    let mut out = Vec::new();
    for item in items {
        out.extend(
            normalizer
                .normalize_provider_stream_item(serde_json::from_value(item.clone()).unwrap()),
        );
    }
    out.extend(normalizer.finish_protocol_ingress_turn());
    out.into_iter().map(|item| item.signal).collect()
}

fn native(index: usize, id: &str, path: &str) -> Value {
    json!({ "tool_calls": [{ "index": index, "id": id, "type": "function", "function": {
        "name": "read_file", "arguments": json!({ "path": path }).to_string() } }] })
}

fn calls(signals: &[RuntimeSignal]) -> usize {
    let started = |signal: &&RuntimeSignal| matches!(signal, RuntimeSignal::ToolCallStarted { .. });
    signals.iter().filter(started).count()
}

fn errors(signals: &[RuntimeSignal]) -> Vec<&str> {
    signals
        .iter()
        .filter_map(|signal| match signal {
            RuntimeSignal::Error { code, .. } => Some(code.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn plan_05_stream_end_needs_a_reason() {
    let text = [json!({ "content": "Half an ans" })];
    assert_eq!(errors(&chat(&text, None)), ["incomplete_stream"]);
    assert!(errors(&chat(&text, Some("stop"))).is_empty());

    let start = json!({ "type": "message_start", "message": { "id": "m", "role": "assistant", "content": [], "model": "x", "usage": {} } });
    let open = json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } });
    let half = json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Half" } });
    let close = json!({ "type": "content_block_stop", "index": 0 });
    let end =
        json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": {} });
    let cut = [start, open, half, close, end];
    assert_eq!(errors(&messages(&cut[..4])), ["incomplete_stream"]);
    assert!(errors(&messages(&cut)).is_empty());
}

#[test]
fn plan_05_reasoning_starts_nothing() {
    let answer = chat(&[json!({ "reasoning_content": TAGGED })], Some("stop"));
    assert_eq!(calls(&answer), 0);
    let answer = chat(&[json!({ "content": TAGGED })], Some("stop"));
    assert_eq!(calls(&answer), 1);
}

#[test]
fn plan_05_call_identity_in_one_answer() {
    let twice = chat(
        &[native(0, "a", "x"), native(1, "a", "x")],
        Some("tool_calls"),
    );
    assert_eq!((calls(&twice), errors(&twice).len()), (1, 0));

    let conflict = chat(
        &[native(0, "a", "x"), native(1, "a", "y")],
        Some("tool_calls"),
    );
    assert_eq!(errors(&conflict), ["conflicting_call_id"]);

    let two = chat(
        &[native(0, "a", "x"), native(1, "b", "x")],
        Some("tool_calls"),
    );
    assert_eq!((calls(&two), errors(&two).len()), (2, 0));

    for order in [[0, 1], [1, 0]] {
        let forms = [json!({ "content": TAGGED }), native(0, "a", "a.txt")];
        let both = chat(&order.map(|at| forms[at].clone()), Some("tool_calls"));
        assert_eq!(calls(&both), 1, "a native call replaces the written one");
    }
}
