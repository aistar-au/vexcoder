//! An answer that ends early: its text is a start of the whole text, its calls are the same or have
//! no arguments, and the events say that something is missing.
use super::{events, judge, made::Dice, reader, recorded, sample};
use serde_json::Value;

#[test]
fn an_answer_that_is_cut_never_passes_for_a_whole_one() {
    let mut dice = Dice(23);
    let answers = recorded();
    let (mut taken, mut cuts) = (0, 0);
    for (name, raw) in sample(&answers) {
        let whole = judge::told(&events([raw.as_bytes()])).0;
        let ends: Vec<usize> = raw.match_indices("\n\n").map(|(at, _)| at + 2).collect();
        let step = (ends.len() / 25).max(1);
        let mut places: Vec<usize> = ends
            .iter()
            .copied()
            .step_by(step)
            .chain(ends.iter().rev().take(5).copied())
            .collect();
        places.extend((0..25).map(|_| dice.below(raw.len())));
        taken += 1;
        cuts += places.len();
        for at in places {
            let cut = events([&raw.as_bytes()[..at]]);
            if reader::data(&raw[..at]).is_empty() {
                // No event is whole, so there is no answer. A part of a frame is an error.
                let only: Vec<_> = cut.iter().map(|event| &event["signal"]["code"]).collect();
                let part = raw[..at].rsplit("\n\n").next().unwrap().trim();
                let error = ["incomplete_sse_frame"; 1];
                let error = &error[..usize::from(!part.is_empty())];
                assert!(only == error, "{name}, byte {at}: {only:?}");
                continue;
            }
            // It ends like any other answer: one start, one end, no gap, and no open block.
            let wrong = judge::told(&cut).1;
            assert!(wrong.is_empty(), "{name}, byte {at}: {wrong:?}");
            let (text, calls) = consumer(&cut);
            let (all, known) = (whole.text.concat(), &whole.calls);
            assert!(all.starts_with(&text), "{name}, byte {at}: other text");
            for (i, (tool, input)) in calls.iter().enumerate() {
                assert_eq!(*tool, known[i].0, "{name}, byte {at}");
                assert!(
                    input.is_none() || *input == known[i].2,
                    "{name}, byte {at}: other arguments"
                );
            }
            let complete = text == all
                && calls.len() == known.len()
                && calls.iter().zip(known).all(|(a, b)| a.1 == b.2);
            let error = cut.iter().any(|event| event["signal"]["type"] == "error");
            assert!(error || complete, "{name}, byte {at}: no error");
        }
    }
    println!("early ends: {taken} answers, {cuts} places");
}

/// Text and calls of events that may stop anywhere. A call without its last arguments has none.
fn consumer(events: &[Value]) -> (String, Vec<(String, Option<Value>)>) {
    let (mut text, mut calls, mut ids) = (String::new(), Vec::new(), Vec::new());
    let mut texts = std::collections::BTreeMap::new();
    for signal in events.iter().map(|event| &event["signal"]) {
        match signal["type"].as_str().unwrap() {
            "transcript_block_start" => {
                texts.insert(
                    signal["index"].as_u64(),
                    signal["block"]["type"] != "tool_call",
                );
            }
            "transcript_block_delta" if texts[&signal["index"].as_u64()] => {
                text.push_str(signal["delta"].as_str().unwrap());
            }
            "tool_call_started" => {
                ids.push(signal["tool_call_id"].clone());
                calls.push((signal["tool_name"].as_str().unwrap().to_string(), None));
            }
            "tool_call_arguments_delta" if signal["arguments"].is_object() => {
                let at = ids
                    .iter()
                    .position(|id| *id == signal["tool_call_id"])
                    .unwrap();
                calls[at].1 = Some(signal["arguments"].clone());
            }
            _ => {}
        }
    }
    (text, calls)
}
