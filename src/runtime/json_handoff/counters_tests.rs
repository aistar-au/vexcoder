//! What is known about the prompt of one attempt, and what is not.
use super::counters::{CacheSource, Counters};
use crate::api::stream::StreamParser;
use serde_json::{Value, json};

fn read(events: &[Value]) -> Counters {
    let mut parser = StreamParser::new();
    for event in events {
        parser
            .process(format!("data: {event}\n\n").as_bytes())
            .unwrap();
    }
    parser.finish();
    parser.counters()
}

fn chat(fields: Value) -> Value {
    let mut chunk = json!({ "id": "m", "choices": [] });
    chunk
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    chunk
}

fn start(usage: Value) -> Value {
    json!({ "type": "message_start", "message": { "id": "m", "role": "assistant", "model": "x",
        "content": [], "usage": usage } })
}

fn more(usage: Value) -> Value {
    json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": usage })
}

#[test]
fn a_zero_is_known_and_a_missing_count_is_not() {
    let zero = read(&[start(
        json!({ "input_tokens": 9, "cache_read_input_tokens": 0 }),
    )]);
    let missing = read(&[start(json!({ "input_tokens": 9 }))]);
    assert_eq!(zero.cached(true), Some((0, CacheSource::Usage)));
    assert_eq!(missing.cached(true), None);
    assert_eq!(
        (zero.problems(true), missing.problems(true)),
        (vec![], vec!["cache_missing"])
    );
    let usage = |details: Value| {
        chat(json!({ "usage": { "prompt_tokens": 9, "prompt_tokens_details": details } }))
    };
    assert_eq!(
        read(&[usage(json!({ "cached_tokens": 0 }))]).cached(true),
        Some((0, CacheSource::Usage))
    );
    assert_eq!(read(&[usage(json!({}))]).cached(true), None);
}

#[test]
fn a_written_cache_is_no_used_cache() {
    let counters = read(&[start(
        json!({ "input_tokens": 9, "cache_creation_input_tokens": 90 }),
    )]);
    assert_eq!(
        (counters.whole_input(), counters.cached(true)),
        (Some(99), None)
    );
    assert_eq!(counters.cache_creation, Some(90));
}

#[test]
fn a_report_that_comes_again_replaces_and_a_part_of_one_keeps_the_rest() {
    let all = json!({ "input_tokens": 9, "cache_read_input_tokens": 90, "output_tokens": 1 });
    let counters = read(&[
        start(all.clone()),
        more(all),
        more(json!({ "output_tokens": 7 })),
    ]);
    assert_eq!(
        (counters.whole_input(), counters.output),
        (Some(99), Some(7))
    );
    assert_eq!(counters.cached(true), Some((90, CacheSource::Usage)));
}

#[test]
fn the_local_dialect_fills_a_gap_and_other_servers_do_not() {
    let progress =
        chat(json!({ "prompt_progress": { "total": 99, "cache": 80, "processed": 99 } }));
    let only = read(std::slice::from_ref(&progress));
    assert_eq!(only.cached(true), Some((80, CacheSource::Progress)));
    assert_eq!((only.cached(false), only.whole_input()), (None, None));
    let timings = chat(
        json!({ "timings": { "cache_n": 90, "prompt_n": 9 }, "usage": { "prompt_tokens": 99 } }),
    );
    let both = read(&[progress, timings]);
    assert_eq!(both.cached(true), Some((90, CacheSource::Timings)));
    assert_eq!((both.cached(false), both.problems(true)), (None, vec![]));
}

#[test]
fn counts_that_contradict_each_other_are_named() {
    let differ = chat(json!({ "timings": { "cache_n": 80, "prompt_n": 9 },
        "usage": { "prompt_tokens": 99, "prompt_tokens_details": { "cached_tokens": 90 } } }));
    let differ = read(&[differ]);
    assert_eq!(differ.cached(true), Some((90, CacheSource::Usage)));
    assert_eq!(
        differ.problems(true),
        ["cache_differs_from_timings", "input_differs_from_timings"]
    );
    let mut last = more(json!({ "output_tokens": 1 }));
    last["timings"] = json!({ "cache_n": 3, "prompt_n": 9 });
    let messages = read(&[
        start(json!({ "input_tokens": 9, "cache_read_input_tokens": 4 })),
        last,
    ]);
    assert_eq!(
        messages.problems(true),
        ["cache_differs_from_timings", "input_differs_from_timings"]
    );
    let more_than_all = chat(
        json!({ "usage": { "prompt_tokens": 9, "prompt_tokens_details": { "cached_tokens": 10 } } }),
    );
    assert_eq!(
        read(&[more_than_all]).problems(true),
        ["cache_exceeds_input"]
    );
}

#[test]
fn a_count_that_is_too_large_is_unknown() {
    let counters = read(&[start(
        json!({ "input_tokens": u64::MAX, "cache_read_input_tokens": 1 }),
    )]);
    assert_eq!(
        (counters.whole_input(), counters.problems(true)),
        (None, vec!["input_too_large"])
    );
}

#[test]
fn a_last_frame_that_cannot_be_read_leaves_the_counts_before_it() {
    let good = start(json!({ "input_tokens": 9, "cache_read_input_tokens": 1 }));
    let counters = read(&[good, more(json!({ "output_tokens": -1 }))]);
    assert_eq!((counters.whole_input(), counters.output), (Some(10), None));
    assert_eq!(counters.problems(true), ["invalid_frame"]);
}
