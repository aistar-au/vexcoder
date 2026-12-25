//! What the token counts of the internal form mean, whatever protocol they came from.
use super::answer_tests::{messages, normalizer};
use super::*;
use crate::api::stream::ChatCompatPayload;
use serde_json::{Value, json};

/// Every usage that an answer reported, as whole prompt, cached part, new part of the cache and
/// tokens written.
fn counts(signals: &[RuntimeSignal]) -> Vec<(u64, u64, u64, u64)> {
    let usages = signals.iter().filter_map(|signal| match signal {
        RuntimeSignal::UsageUpdated { usage } => Some(usage),
        RuntimeSignal::PulseEnd { usage, .. } => usage.as_ref(),
        _ => None,
    });
    usages
        .map(|usage| {
            (
                usage.input,
                usage.cache_read_input,
                usage.cache_creation_input,
                usage.output,
            )
        })
        .collect()
}

/// A server sends its counts several times. Each is a new state and adds nothing to the last one.
#[test]
fn counts_that_come_again_are_not_added() {
    let start = |usage: Value| {
        json!({ "type": "message_start", "message": { "id": "m", "role": "assistant", "model": "x",
            "content": [], "usage": usage } })
    };
    let more = |usage: Value| {
        json!({ "type": "message_delta", "usage": usage,
            "delta": { "stop_reason": "end_turn", "stop_sequence": null } })
    };
    let all = json!({ "input_tokens": 40, "cache_read_input_tokens": 7_000,
        "cache_creation_input_tokens": 60, "output_tokens": 1 });
    let signals = messages(&[
        start(all.clone()),
        more(all),
        // Only what changed. The rest stays.
        more(json!({ "output_tokens": 5 })),
        more(json!({ "cache_read_input_tokens": 7_010 })),
        more(json!({ "input_tokens": 30 })),
        json!({ "type": "message_stop" }),
    ]);
    let last = (7_100, 7_010, 60, 5);
    assert_eq!(
        counts(&signals),
        [
            (7_100, 7_000, 60, 1),
            (7_100, 7_000, 60, 1),
            (7_100, 7_000, 60, 5),
            (7_110, 7_010, 60, 5),
            last,
            last
        ]
    );
}

/// The same prompt with the same cached part has the same counts on both protocols.
#[test]
fn chat_and_messages_count_a_prompt_alike() {
    let mut normalizer = normalizer();
    let mut out = Vec::new();
    for (cached, written) in [(None, 1), (Some(7_010), 1), (Some(7_010), 5)] {
        let mut usage = json!({ "prompt_tokens": 7_040, "completion_tokens": written });
        if let Some(cached) = cached {
            usage["prompt_tokens_details"] = json!({ "cached_tokens": cached });
        }
        let payload = json!({ "id": "m", "choices": [], "usage": usage });
        let payload = ChatCompatPayload::Chunk(serde_json::from_value(payload).unwrap());
        out.extend(normalizer.normalize_chat_compat_payload(payload));
    }
    let chat: Vec<_> = out.into_iter().map(|item| item.signal).collect();
    let usage = json!({ "input_tokens": 30, "cache_read_input_tokens": 7_010, "output_tokens": 5 });
    let start = json!({ "type": "message_start", "message": { "id": "m", "role": "assistant",
        "model": "x", "content": [], "usage": usage } });
    assert_eq!(counts(&chat)[0], (7_040, 0, 0, 1));
    assert_eq!(counts(&chat)[2], counts(&messages(&[start]))[0]);
}
