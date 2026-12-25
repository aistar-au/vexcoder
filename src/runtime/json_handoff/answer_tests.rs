//! What one answer of a provider may start, and when it counts as finished.
use super::tool_calls::PARSED_ARGUMENT_BYTES;
use super::*;
use crate::api::stream::ChatCompatPayload;
use serde_json::{Value, json};

const TAGGED: &str =
    "<tool_call><function=read_file><parameter=path>a.txt</parameter></function></tool_call>";

/// Has the form of a runtime name.
const NAMED: &str = "tx_0123456789abcdef0123456789abcdef";

pub(super) fn normalizer() -> RuntimeEnvelopeNormalizer {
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
pub(super) fn messages(items: &[Value]) -> Vec<RuntimeSignal> {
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

#[test]
fn plan_05_a_call_keeps_one_identity_until_its_result() {
    let mut normalizer = normalizer();
    let input = json!({ "path": "a.txt" });
    let started = |id: &str| RuntimeSignal::ToolCallStarted {
        tool_call_id: id.into(),
        tool_name: "read_file".into(),
        arguments: json!({}),
        status: ToolStatus::Pending,
        started_at: String::new(),
    };
    let status = |id: &str, status| RuntimeSignal::ToolCallStatusUpdated {
        tool_call_id: id.into(),
        status,
    };
    let sent = [
        started(NAMED),
        status(NAMED, ToolStatus::Cancelled),
        started("tx_1_9a2f"),
        RuntimeSignal::ToolCallArgumentsDelta {
            tool_call_id: "tx_1_9a2f".into(),
            tool_name: None,
            delta: String::new(),
            status: ToolStatus::Pending,
            arguments: Some(input.clone()),
            invalid_json: false,
        },
        status("tx_1_9a2f", ToolStatus::Executing),
        status("tx_1_9a2f", ToolStatus::Complete),
        RuntimeSignal::ToolCallCompleted {
            evidence: None,
            tool_call_id: "tx_1_9a2f".into(),
            tool_name: None,
            status: ToolStatus::Complete,
            started_at: None,
            completed_at: String::new(),
            duration_ms: None,
            output: "text".into(),
        },
    ];
    let mut envelopes = Vec::new();
    for signal in sent.clone() {
        envelopes.extend(normalizer.wrap_update(&UiUpdate::Signal(signal.into())));
    }
    let starts = [&envelopes[0], &envelopes[2]].map(|start| Some(start.frame_id.clone()));
    let parents = envelopes.iter().map(|item| item.parent_frame_id.clone());
    let [first, second] = starts;
    let calls = [
        None,
        first,
        None,
        second.clone(),
        second.clone(),
        second.clone(),
        second,
    ];
    assert_eq!(
        parents.collect::<Vec<_>>(),
        calls,
        "each event names its start"
    );
    let signals: Vec<_> = envelopes.into_iter().map(|item| item.signal).collect();
    assert_eq!(signals, sent, "nothing is added or replaced");

    let ids: Vec<_> = signals
        .iter()
        .filter_map(|signal| match signal {
            RuntimeSignal::ToolCallStarted { tool_call_id, .. } => Some(tool_call_id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 2, "one start for each call");
    assert_eq!(ids[0], NAMED, "a canonical name is not replaced");
    assert_eq!(ids[1], "tx_1_9a2f", "the older form stays too");
    let states: Vec<_> = signals
        .iter()
        .filter_map(|signal| match signal {
            RuntimeSignal::ToolCallStatusUpdated {
                tool_call_id,
                status,
            } => Some((tool_call_id, status.clone())),
            RuntimeSignal::ToolCallCompleted { tool_call_id, .. } => {
                Some((tool_call_id, ToolStatus::Complete))
            }
            RuntimeSignal::ToolCallFailed { .. } => panic!("no call failed"),
            _ => None,
        })
        .collect();
    let expected = [
        (ids[0], ToolStatus::Cancelled),
        (ids[1], ToolStatus::Executing),
        (ids[1], ToolStatus::Complete),
        (ids[1], ToolStatus::Complete),
    ];
    assert_eq!(states, expected);
    assert!(signals.iter().any(|signal| matches!(signal,
        RuntimeSignal::ToolCallArgumentsDelta { arguments: Some(arguments), .. } if *arguments == input)));
}

#[test]
fn plan_05_a_provider_never_names_a_call_and_names_do_not_repeat() {
    let mut names = std::collections::HashSet::new();
    for _ in 0..2_000 {
        // Every request has a new normaliser. This provider sends the name of an older call.
        let signals = chat(&[native(0, NAMED, "a.txt")], Some("tool_calls"));
        let name = signals.iter().find_map(|signal| match signal {
            RuntimeSignal::ToolCallStarted { tool_call_id, .. } => Some(tool_call_id.clone()),
            _ => None,
        });
        let name = name.expect("a started call");
        assert_ne!(name, NAMED);
        assert!(names.insert(name), "two calls have one name");
    }
}

#[test]
fn plan_05_the_ingress_shows_every_fragment_and_the_arguments_last() {
    let mut normalizer = normalizer();
    let block = StreamBlock::ToolCall {
        id: NAMED.into(),
        name: "read_file".into(),
        input: json!({}),
        status: ToolStatus::Pending,
    };
    let _ = normalizer.open_block(0, block);
    let fragments = ["{\"path\":", "\"a\"}", " ", ""];
    PARSED_ARGUMENT_BYTES.set(0);
    let mut out = Vec::new();
    for delta in fragments.map(String::from) {
        out.extend(normalizer.add_to_block(0, delta));
    }
    assert_eq!(PARSED_ARGUMENT_BYTES.get(), 0, "parsed before the close");
    out.extend(normalizer.close_block(0));
    assert_eq!(PARSED_ARGUMENT_BYTES.get(), 13, "parsed once");

    let (mut text, mut shown) = (Vec::new(), Vec::new());
    for item in out {
        match item.signal {
            RuntimeSignal::TranscriptBlockDelta { delta, .. } => text.push(delta),
            RuntimeSignal::ToolCallArgumentsDelta {
                delta, arguments, ..
            } => shown.push((delta, arguments)),
            _ => {}
        }
    }
    assert_eq!(text, fragments[..3]);
    let values = [None, None, None, Some(json!({ "path": "a" }))];
    let expected: Vec<_> = fragments
        .map(String::from)
        .into_iter()
        .zip(values)
        .collect();
    assert_eq!(shown, expected);
}
