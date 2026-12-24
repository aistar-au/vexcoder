//! The arguments of a call are text until the call closes. Then they are parsed once.
use super::tool_calls::{MAX_ARGUMENT_BYTES, PARSED_ARGUMENT_BYTES};
use super::*;
use crate::api::stream::StreamParser;
use serde_json::{Value, json};

const PROTOCOLS: [bool; 2] = [true, false];
const PATH: &str = r#"{"path":"a é.txt","content":"}{\"\\"}"#;

fn frame(item: Value) -> Vec<u8> {
    format!("data: {item}\n\n").into_bytes()
}

fn chat(delta: Value, reason: Option<&str>) -> Vec<u8> {
    frame(
        json!({ "id": "m", "choices": [{ "index": 0, "delta": delta, "finish_reason": reason }] }),
    )
}

fn start(is_chat: bool, index: usize, id: &str) -> Vec<u8> {
    match is_chat {
        true => chat(
            json!({ "tool_calls": [{ "index": index, "id": id, "function": { "name": "write_file" } }] }),
            None,
        ),
        false => frame(json!({ "type": "content_block_start", "index": index,
            "content_block": { "type": "tool_use", "id": id, "name": "write_file", "input": {} } })),
    }
}

fn fragment(is_chat: bool, index: usize, text: &str) -> Vec<u8> {
    match is_chat {
        true => chat(
            json!({ "tool_calls": [{ "index": index, "function": { "arguments": text } }] }),
            None,
        ),
        false => frame(json!({ "type": "content_block_delta", "index": index,
            "delta": { "type": "input_json_delta", "partial_json": text } })),
    }
}

/// Closes the calls and gives a reason that is not the output limit.
fn close(is_chat: bool, blocks: usize) -> Vec<u8> {
    if is_chat {
        return chat(json!({}), Some("tool_calls"));
    }
    let stop = |index| frame(json!({ "type": "content_block_stop", "index": index }));
    let mut out: Vec<u8> = (0..blocks).flat_map(stop).collect();
    out.extend(frame(
        json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" }, "usage": {} }),
    ));
    out
}

struct Answer(StreamParser, Vec<RuntimeSignal>);

impl Answer {
    fn new() -> Self {
        Self(StreamParser::new(), Vec::new())
    }

    fn send(&mut self, bytes: &[u8]) -> &mut Self {
        let out = self.0.process(bytes).unwrap();
        self.1.extend(out.into_iter().map(|item| item.signal));
        self
    }

    fn end(&mut self) -> &mut Self {
        let out = self.0.finish();
        self.1.extend(out.into_iter().map(|item| item.signal));
        self
    }

    fn arguments(&self) -> Vec<&Value> {
        let signals = self.1.iter();
        let read = signals.filter_map(|signal| match signal {
            RuntimeSignal::ToolCallArgumentsDelta { arguments, .. } => arguments.as_ref(),
            _ => None,
        });
        read.collect()
    }

    fn errors(&self) -> Vec<&str> {
        let signals = self.1.iter();
        let codes = signals.filter_map(|signal| match signal {
            RuntimeSignal::Error { code, .. } => Some(code.as_str()),
            _ => None,
        });
        codes.collect()
    }

    /// The bytes of argument text that were passed on, and the number of calls marked invalid.
    fn shown(&self) -> (usize, usize) {
        self.1
            .iter()
            .fold((0, 0), |(bytes, bad), signal| match signal {
                RuntimeSignal::ToolCallArgumentsDelta {
                    delta,
                    invalid_json,
                    ..
                } => (bytes + delta.len(), bad + usize::from(*invalid_json)),
                _ => (bytes, bad),
            })
    }
}

/// One call from its fragments.
fn one_call(is_chat: bool, fragments: &[&str]) -> Answer {
    let mut answer = Answer::new();
    answer.send(&start(is_chat, 0, "a"));
    for text in fragments {
        answer.send(&fragment(is_chat, 0, text));
    }
    assert!(answer.arguments().is_empty(), "arguments before the close");
    answer.send(&close(is_chat, 1)).end();
    answer
}

/// An object of exactly this many bytes.
fn object(bytes: usize) -> String {
    let empty = r#"{"content":""}"#.len();
    format!(r#"{{"content":"{}"}}"#, "x".repeat(bytes - empty))
}

fn pieces(text: &str, size: usize) -> Vec<&str> {
    let bytes = text.as_bytes().chunks(size);
    bytes
        .map(|part| std::str::from_utf8(part).unwrap())
        .collect()
}

#[test]
fn plan_05_arguments_split_anywhere_are_read_at_the_close() {
    let expected: Value = serde_json::from_str(PATH).unwrap();
    for is_chat in PROTOCOLS {
        for (at, _) in PATH.char_indices().skip(1) {
            let answer = one_call(is_chat, &[&PATH[..at], &PATH[at..]]);
            assert_eq!(
                (answer.arguments(), answer.errors()),
                (vec![&expected], vec![])
            );
        }
        let open = [start(is_chat, 0, "a"), fragment(is_chat, 0, PATH)].concat();
        for at in 0..=open.len() {
            let mut answer = Answer::new();
            answer.send(&open[..at]).send(&open[at..]);
            assert!(answer.arguments().is_empty(), "arguments before the close");
            answer.send(&close(is_chat, 1)).end();
            assert_eq!(
                (answer.arguments(), answer.errors()),
                (vec![&expected], vec![])
            );
        }
    }
}

#[test]
fn plan_05_an_object_that_is_valid_halfway_is_not_the_arguments() {
    for is_chat in PROTOCOLS {
        let answer = one_call(is_chat, &[r#"{"path":"a"}"#, r#"{"path":"b"}"#]);
        assert!(answer.arguments().is_empty());
        assert_eq!(answer.errors(), ["incomplete_tool_arguments"]);
    }
}

#[test]
fn plan_05_broken_arguments_are_one_error_on_both_protocols() {
    for is_chat in PROTOCOLS {
        for text in [r#"{"path":"a"#, r#"{"path" "a"}"#, "[1]", "null", "}"] {
            let answer = one_call(is_chat, &[text]);
            assert_eq!(answer.errors(), ["incomplete_tool_arguments"], "{text}");
            assert_eq!(
                (answer.arguments().len(), answer.shown().1),
                (0, 1),
                "{text}"
            );
        }
    }
}

#[test]
fn plan_05_a_whole_object_at_the_start_needs_no_fragments() {
    let input = json!({ "path": "a" });
    let whole = chat(
        json!({ "tool_calls": [{ "index": 0, "id": "a",
            "function": { "name": "write_file", "arguments": input } }] }),
        None,
    );
    let block = json!({ "type": "tool_use", "id": "a", "name": "write_file", "input": input });
    let block = frame(json!({ "type": "content_block_start", "index": 0, "content_block": block }));
    for (is_chat, bytes) in [(true, whole), (false, block)] {
        let mut answer = Answer::new();
        answer.send(&bytes).send(&close(is_chat, 1)).end();
        assert!(answer.errors().is_empty());
        assert!(answer.1.iter().any(|signal| matches!(signal,
            RuntimeSignal::ToolCallStarted { arguments, .. } if *arguments == input)));
    }
}

#[test]
fn plan_05_a_block_without_an_end_is_not_a_finished_call() {
    let mut answer = Answer::new();
    let end = json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" } });
    answer.send(&start(false, 0, "a"));
    answer.send(&fragment(false, 0, PATH)).send(&frame(end));
    assert_eq!(answer.end().errors(), ["incomplete_tool_arguments"]);
}

#[test]
fn plan_05_arguments_of_one_call_stop_at_the_limit() {
    let (whole, more) = (object(MAX_ARGUMENT_BYTES), object(MAX_ARGUMENT_BYTES + 1));
    for is_chat in PROTOCOLS {
        let answer = one_call(is_chat, &pieces(&whole, 65_536));
        assert_eq!(answer.arguments().len(), 1);
        assert!(answer.errors().is_empty());

        // What follows is neither kept nor passed on.
        let mut parts = pieces(&more, 65_536);
        parts.extend(pieces(&whole, 65_536));
        let answer = one_call(is_chat, &parts);
        assert_eq!(answer.errors(), ["tool_arguments_too_large"]);
        assert!(answer.arguments().is_empty());
        assert!(answer.shown().0 <= MAX_ARGUMENT_BYTES);
    }
}

#[test]
fn plan_05_the_limit_holds_for_nameless_written_and_repeated_calls() {
    let more = object(MAX_ARGUMENT_BYTES + 1);
    let mut nameless = Answer::new();
    for part in pieces(&more, 65_536) {
        nameless.send(&fragment(true, 0, part));
    }
    nameless.send(&start(true, 0, "a")).send(&close(true, 1));
    assert_eq!(nameless.end().errors(), ["tool_arguments_too_large"]);

    let mut written = Answer::new();
    let call = format!("<tool_call>{{\"name\":\"write_file\",\"arguments\":{more}}}</tool_call>");
    for part in pieces(&call, 65_536) {
        written.send(&chat(json!({ "content": part }), None));
    }
    written.send(&chat(json!({}), Some("stop")));
    assert_eq!(written.end().errors(), ["tool_arguments_too_large"]);

    for is_chat in PROTOCOLS {
        let mut twice = Answer::new();
        twice.send(&start(is_chat, 0, "a"));
        twice.send(&fragment(is_chat, 0, PATH));
        twice.send(&start(is_chat, 1, "a"));
        for part in pieces(&more, 65_536) {
            twice.send(&fragment(is_chat, 1, part));
        }
        twice.send(&close(is_chat, 2)).end();
        assert_eq!(twice.errors(), ["tool_arguments_too_large"]);
    }
}

#[test]
fn plan_05_interleaved_calls_keep_their_own_arguments() {
    let texts = [
        r#"{"path":"a","content":"1"}"#,
        r#"{"path":"b","content":"2"}"#,
    ];
    for is_chat in PROTOCOLS {
        let mut answer = Answer::new();
        answer
            .send(&start(is_chat, 0, "a"))
            .send(&start(is_chat, 1, "b"));
        for (first, second) in pieces(texts[0], 5).into_iter().zip(pieces(texts[1], 5)) {
            answer.send(&fragment(is_chat, 0, first));
            answer.send(&fragment(is_chat, 1, second));
        }
        assert!(answer.arguments().is_empty(), "arguments before the close");
        answer.send(&close(is_chat, 2)).end();
        let expected = texts.map(|text| serde_json::from_str::<Value>(text).unwrap());
        assert_eq!(answer.arguments(), expected.iter().collect::<Vec<_>>());
        assert!(answer.errors().is_empty());
    }
}

#[test]
fn plan_05_every_byte_of_the_arguments_is_parsed_once() {
    let text = object(200_000);
    for is_chat in PROTOCOLS {
        PARSED_ARGUMENT_BYTES.set(0);
        let answer = one_call(is_chat, &pieces(&text, 100));
        assert_eq!(answer.arguments().len(), 1);
        assert_eq!(PARSED_ARGUMENT_BYTES.get(), text.len());
    }
}
