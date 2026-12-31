use super::*;
use crate::api::stream::{StreamParser, strict_json};
use serde_json::{Value, json};

fn round(data: &[Value]) -> Vec<RuntimeEnvelope> {
    let mut parser = StreamParser::new();
    let mut frames = Vec::new();
    for row in data {
        frames.extend(
            parser
                .process(format!("data: {row}\n\n").as_bytes())
                .unwrap(),
        );
        assert!(
            frames.iter().all(|e| e.call_origin.is_none()),
            "released before close"
        );
    }
    frames.extend(parser.finish().unwrap());
    frames
}

fn rejected(data: &[Value], expected: &str) {
    let frames = round(data);
    assert!(!frames.iter().any(|f| matches!(
        f.signal,
        RuntimeSignal::ToolCallStarted { .. } | RuntimeSignal::ApprovalRequest { .. }
    )));
    let errors = frames
        .iter()
        .filter_map(|f| match &f.signal {
            RuntimeSignal::Error { code, .. } => Some(code.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(errors, [expected]);
}

fn start(index: usize, block: Value) -> Value {
    json!({"type":"content_block_start","index":index,"content_block":block})
}

fn fragment(index: usize, text: &str) -> Value {
    json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":text}})
}

fn stop(index: usize) -> Value {
    json!({"type":"content_block_stop","index":index})
}

fn end() -> Value {
    json!({"type":"message_stop"})
}

#[test]
fn all_ten_recorded_cuts_fail_without_releasing_a_call() {
    // Each row is identified by its archive blob and zero-based request.
    // The ten original assemblies are prefixes of the longest one.
    let fixture = strict_json::parse(include_str!(
        "../../../../tests/fixtures/runtime_contract/messages-cuts.json"
    ))
    .unwrap();
    let rows = fixture["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 10);
    let mut seen = BTreeSet::new();
    for row in rows {
        assert!(seen.insert(row["blob"].as_str().unwrap()));
        let index = row["index"].as_u64().unwrap() as usize;
        let bytes = row["bytes"].as_u64().unwrap() as usize;
        let arguments = &fixture["arguments"].as_str().unwrap()[..bytes];
        assert!(strict_json::parse(arguments).unwrap_err().is_eof());
        assert!(row["block"].get("input").is_none());
        rejected(
            &[
                start(index, row["block"].clone()),
                fragment(index, arguments),
                stop(index),
                json!({"type":"message_delta","delta":{"stop_reason":fixture["stop_reason"]}}),
                end(),
            ],
            "cut_tool_call",
        );
    }
}

#[test]
fn messages_input_presence_and_fragment_bindings_are_distinct() {
    let mut block = json!({"type":"tool_use","name":"git_status","id":"a"});
    let missing = start(2, block.clone());
    rejected(
        &[missing.clone(), stop(2), end()],
        "incomplete_tool_arguments",
    );
    block["input"] = Value::Null;
    rejected(
        &[start(2, block.clone()), stop(2), end()],
        "provider_content_block_start_decode",
    );
    block["input"] = json!({});
    for data in [
        vec![start(2, block.clone()), stop(2), end()],
        vec![
            missing.clone(),
            fragment(2, "{"),
            fragment(2, "}"),
            stop(2),
            end(),
        ],
    ] {
        let frames = round(&data);
        assert_eq!(
            frames
                .iter()
                .filter(|e| matches!(&e.call_origin,Some(CallOrigin::Native{id}) if id=="a"))
                .count(),
            1
        );
    }
    block["input"] = json!({"path":"a.rs"});
    rejected(
        &[start(2, block), fragment(2, "{}"), stop(2), end()],
        "incomplete_tool_arguments",
    );
    rejected(
        &[missing.clone(), fragment(3, "{}"), stop(2), end()],
        "invalid_tool_index",
    );
    rejected(
        &[
            missing.clone(),
            fragment(2, "{}"),
            stop(2),
            missing.clone(),
            end(),
        ],
        "invalid_tool_index",
    );
    rejected(
        &[missing.clone(), fragment(2, "{}"), end()],
        "incomplete_tool_arguments",
    );
    rejected(
        &[
            missing,
            fragment(2, r#"{"k":{"p":1,"\u0070":1}}"#),
            stop(2),
            end(),
        ],
        "incomplete_tool_arguments",
    );
}

#[test]
fn reverse_completion_preserves_start_order_and_distinct_provider_ids() {
    let open = |index, id| start(index, json!({"type":"tool_use","name":"read_file","id":id}));
    let frames = round(&[
        open(4, "second-index"),
        open(1, "first-index"),
        fragment(4, r#"{"path":"#),
        fragment(1, r#"{"path":"a.rs"}"#),
        stop(1),
        fragment(4, r#""a.rs"}"#),
        stop(4),
        end(),
    ]);
    let calls = frames
        .iter()
        .filter_map(|e| match (&e.call_origin, &e.signal) {
            (Some(CallOrigin::Native { id }), RuntimeSignal::ToolCallStarted { arguments, .. }) => {
                assert_eq!(arguments, &json!({"path":"a.rs"}));
                Some(id.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls, ["second-index", "first-index"]);
}

#[test]
fn ambiguous_native_calls_block_written_fallback_in_both_orders() {
    let written = json!({"content":"<function=git_status>{}</function>"});
    let initial = json!({"index":2,"id":"native","type":"function","function":{"name":"git_status","arguments":"{"}});
    let chunk = |delta| json!({"choices":[{"index":0,"delta":delta}]});
    for continuation in [
        json!({"index":2,"id":"other","function":{"arguments":"}"}}),
        json!({"index":2,"type":"other","function":{"arguments":"}"}}),
        json!({"index":2,"function":{"name":"other","arguments":"}"}}),
        initial.clone(),
    ] {
        let a = chunk(written.clone());
        let b = chunk(json!({"tool_calls":[initial]}));
        let c = chunk(json!({"tool_calls":[continuation]}));
        rejected(&[a.clone(), b.clone(), c.clone()], "invalid_tool_identity");
        rejected(&[b, a, c], "invalid_tool_identity");
    }
    rejected(
        &[chunk(
            json!({"tool_calls":[{"id":"a","type":"function","function":{"name":"git_status","arguments":"{}"}}]}),
        )],
        "invalid_tool_index",
    );
    rejected(
        &[chunk(
            json!({"tool_calls":[{"index":0,"id":"a","function":{"name":"git_status","arguments":"{}"}}]}),
        )],
        "invalid_tool_identity",
    );
}

#[test]
fn closed_malformed_call_has_only_diagnostic_provenance() {
    let frames = round(&[json!({"choices":[{"index":0,"delta":{"tool_calls":[
        {"index":0,"type":"function","id":"a","function":{"name":"git_status","arguments":"not json"}},
        {"index":1,"type":"function","id":"b","function":{"name":"git_status","arguments":"{}"}}
    ]},"finish_reason":"tool_calls"}]})]);
    let origins = frames
        .into_iter()
        .filter_map(|e| e.call_origin)
        .collect::<Vec<_>>();
    assert_eq!(
        origins,
        [
            CallOrigin::RejectedNative { id: "a".into() },
            CallOrigin::Native { id: "b".into() }
        ]
    );
}

#[test]
fn thinking_blocks_and_fields_do_not_feed_written_grammar() {
    let secret = "<function=git_status>{}</function>";
    for data in [
        vec![
            start(0, json!({"type":"thinking","thinking":secret})),
            stop(0),
            end(),
        ],
        vec![json!({"choices":[{"index":0,"delta":{"reasoning":secret},"finish_reason":"stop"}]})],
        vec![
            json!({"choices":[{"index":0,"delta":{"reasoning_content":secret},"finish_reason":"stop"}]}),
        ],
    ] {
        rejected(&data, "empty_answer");
        assert!(
            !serde_json::to_string(&round(&data))
                .unwrap()
                .contains(secret)
        );
    }
}

#[test]
fn repeated_usage_snapshots_preserve_v1_counters_and_whole_input() {
    for (protocol, frame) in [
        (
            ModelProtocol::MessagesV1,
            json!({"type":"message_delta","delta":{},"usage":{"input_tokens":30,"cache_creation_input_tokens":10,"cache_read_input_tokens":7000}}),
        ),
        (
            ModelProtocol::ChatCompat,
            json!({"choices":[],"usage":{"prompt_tokens":7040,"prompt_tokens_details":{"cached_tokens":7000}}}),
        ),
    ] {
        let frames = round(&[frame.clone(), frame]);
        let snapshots = frames
            .iter()
            .filter_map(|e| match &e.signal {
                RuntimeSignal::UsageUpdated { usage }
                | RuntimeSignal::PulseEnd {
                    usage: Some(usage), ..
                } => Some(usage),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(snapshots.len(), 3);
        let usage = snapshots[0];
        assert!(snapshots.iter().all(|&s| s == usage));
        assert_eq!(usage.whole_input(protocol), Some(7040));
        match protocol {
            ModelProtocol::MessagesV1 => assert_eq!(
                (
                    usage.input,
                    usage.cache_creation_input,
                    usage.cache_read_input
                ),
                (30, 10, 7000)
            ),
            ModelProtocol::ChatCompat => {
                assert_eq!(usage.input, 7040);
                assert_eq!(
                    usage.prompt_tokens_details.as_ref().unwrap().cached_tokens,
                    Some(7000)
                );
            }
        }
    }
}

mod chat;
mod repeated;
