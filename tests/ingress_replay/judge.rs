//! Compares the events of the program with what the second reader found in the same bytes.
use super::reader::{Answer, reason};
use serde_json::Value;
use std::collections::BTreeMap;

/// What a consumer of the events knows at the end, without names that differ between protocols.
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Told {
    pub text: Vec<String>,
    /// Tool, text of the arguments, arguments. None: said to be broken.
    pub calls: Vec<(String, String, Option<Value>)>,
    pub ended: Option<&'static str>,
    pub errors: Vec<String>,
    pub tokens: Option<(u64, u64, u64)>,
}

/// Reads the events as a consumer does. Every broken rule of the event stream is a finding.
pub fn told(events: &[Value]) -> (Told, Vec<String>) {
    let (mut told, mut wrong) = (Told::default(), Vec::new());
    let mut rule = |kept: bool, what: &str| {
        if !kept {
            wrong.push(what.to_string());
        }
    };
    let kind = |event: &Value| event["signal"]["type"].as_str().unwrap().to_string();
    let count = |name: &str| events.iter().filter(|event| kind(event) == name).count();
    rule(
        count("pulse_start") == 1 && kind(&events[0]) == "pulse_start",
        "one start, first",
    );
    rule(
        count("pulse_end") == 1 && kind(events.last().unwrap()) == "pulse_end",
        "one end, last",
    );
    // Number of a block: is it open, and does it hold a call?
    let mut blocks: BTreeMap<u64, (bool, bool)> = BTreeMap::new();
    // The block of each call, and the text that the block shows.
    let mut shown: Vec<(u64, String)> = Vec::new();
    let mut calls: Vec<(String, String, bool)> = Vec::new();
    for (i, event) in events.iter().enumerate() {
        rule(event["seq"] == i as u64 + 1, "numbers without a gap");
        rule(
            event["task_id"] == events[0]["task_id"],
            "one name for the answer",
        );
        let signal = &event["signal"];
        let index = signal["index"].as_u64().unwrap_or_default();
        let open = blocks.get(&index).is_some_and(|block| block.0);
        match signal["type"].as_str().unwrap() {
            "transcript_block_start" => {
                let is_call = signal["block"]["type"] == "tool_call";
                blocks.insert(index, (true, is_call));
                if is_call {
                    shown.push((index, String::new()));
                }
            }
            "transcript_block_delta" => {
                rule(open, "text only for an open block");
                let delta = signal["delta"].as_str().unwrap();
                if blocks.get(&index).is_some_and(|block| !block.1) {
                    told.text.push(delta.into());
                } else if let Some(call) = shown.iter_mut().rev().find(|call| call.0 == index) {
                    call.1.push_str(delta);
                }
            }
            "transcript_block_complete" => {
                rule(open, "only an open block closes");
                blocks.insert(index, (false, false));
            }
            "tool_call_started" => {
                let id = signal["tool_call_id"].as_str().unwrap();
                rule(calls.iter().all(|call| call.0 != id), "a call starts once");
                calls.push((id.into(), event["frame_id"].as_str().unwrap().into(), false));
                let name = signal["tool_name"].as_str().unwrap().to_string();
                told.calls
                    .push((name, String::new(), Some(signal["arguments"].clone())));
            }
            "tool_call_arguments_delta" => {
                let at = calls
                    .iter()
                    .position(|call| signal["tool_call_id"] == call.0);
                let Some(at) = at else {
                    rule(false, "arguments follow the start of their call");
                    continue;
                };
                rule(!calls[at].2, "no arguments after the last ones");
                rule(
                    event["parent_frame_id"] == calls[at].1,
                    "arguments name the start",
                );
                told.calls[at].1.push_str(signal["delta"].as_str().unwrap());
                if signal["invalid_json"] == true {
                    (told.calls[at].2, calls[at].2) = (None, true);
                } else if signal["arguments"].is_object() {
                    (told.calls[at].2, calls[at].2) = (Some(signal["arguments"].clone()), true);
                }
            }
            "server_metadata" => {
                let data = &signal["metadata"];
                let ended = reason(&data["finish_reason"]).or(reason(&data["stop_reason"]));
                rule(
                    ended.is_none() || told.ended.is_none(),
                    "one reason for the end",
                );
                told.ended = ended.or(told.ended);
            }
            "error" => told.errors.push(signal["code"].as_str().unwrap().into()),
            "pulse_end" => {
                let usage = &signal["usage"];
                let count = |name: &str| usage[name].as_u64().unwrap_or_default();
                let cached = count("cache_read_input") + count("cache_creation_input");
                rule(
                    cached <= count("input"),
                    "cached tokens are a part of the prompt",
                );
                told.tokens = usage
                    .is_object()
                    .then(|| (count("input"), count("cache_read_input"), count("output")));
            }
            _ => {}
        }
    }
    rule(blocks.values().all(|block| !block.0), "every block closes");
    let sent = told.calls.iter().map(|call| &call.1);
    rule(
        sent.eq(shown.iter().map(|call| &call.1)),
        "a block shows the text of its call",
    );
    (told, wrong)
}

/// What the events should have told.
pub fn expected(answer: &Answer) -> Told {
    let calls = answer.calls.iter();
    let broken = calls.clone().filter(|call| call.input().is_none()).count();
    let mut errors = vec!["incomplete_tool_arguments".to_string(); broken];
    if answer.ended.is_none() && !answer.closed {
        errors.push("incomplete_stream".into());
    }
    Told {
        text: answer.text.clone(),
        calls: calls
            .map(|call| (call.name.clone(), call.text.clone(), call.input()))
            .collect(),
        ended: answer.ended,
        errors,
        tokens: answer.tokens,
    }
}

pub fn judge(answer: &Answer, events: &[Value]) -> Vec<String> {
    let (told, mut wrong) = told(events);
    let expected = expected(answer);
    for (what, same) in [
        ("text", told.text == expected.text),
        ("calls", told.calls == expected.calls),
        ("reason for the end", told.ended == expected.ended),
        ("errors", told.errors == expected.errors),
        ("tokens", told.tokens == expected.tokens),
    ] {
        if !same {
            wrong.push(format!("{what} differ"));
        }
    }
    wrong
}
