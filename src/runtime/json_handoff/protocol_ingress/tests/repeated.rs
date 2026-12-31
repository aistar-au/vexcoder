use super::*;

// Windows Messages 902, carriage, round 15. The stream ended before
// task-edit/1 received a local call ID for l1ha5leB4GjEXWH87KNhlIMfbqaEmrrL.
#[test]
fn recorded_repeated_start_preserves_the_output_limit() {
    let wire =
        include_str!("../../../../../tests/fixtures/runtime_contract/messages-repeated-start.sse");
    let events: Vec<Value> = wire
        .lines()
        .filter_map(|s| s.strip_prefix("data: "))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(events[1], events[481]);
    assert_eq!(events[482]["delta"]["partial_json"], "\\n");
    rejected(&events, "cut_tool_call");
}

fn header() -> Value {
    start(0, json!({"type":"tool_use","id":"a","name":"edit_file"}))
}

fn reason(value: &str) -> Value {
    json!({"type":"message_delta","delta":{"stop_reason":value}})
}

#[test]
fn repeated_start_needs_a_complete_continuation_and_tool_stop() {
    let raw = r#"{"path":"a.rs","old_str":"x","new_str":"y"}"#;
    let (prefix, suffix) = raw.split_at(12);
    for (tail, why, code) in [
        (raw, "tool_use", "incomplete_tool_arguments"),
        (suffix, "max_tokens", "cut_tool_call"),
        (suffix, "end_turn", "incomplete_response"),
    ] {
        rejected(
            &[
                header(),
                fragment(0, prefix),
                header(),
                fragment(0, tail),
                stop(0),
                reason(why),
                end(),
            ],
            code,
        );
    }
}

#[test]
fn a_repeated_start_cannot_replace_an_edit_or_reopen_a_closed_block() {
    for block in [
        json!({"type":"text","text":""}),
        json!({"type":"tool_use","id":"a","name":"apply_patch"}),
        json!({"type":"tool_use","id":"b","name":"edit_file"}),
        json!({"type":"tool_use","id":"a","name":"edit_file","input":{"path":"b"}}),
    ] {
        rejected(
            &[
                header(),
                fragment(0, "{"),
                start(0, block),
                fragment(0, "}"),
                stop(0),
                reason("tool_use"),
                end(),
            ],
            "invalid_tool_identity",
        );
    }
    rejected(
        &[header(), fragment(0, "{}"), stop(0), header(), end()],
        "invalid_tool_index",
    );
}

#[test]
fn repeated_text_header_preserves_the_open_text() {
    let text = start(0, json!({"type":"text","text":""}));
    let delta = |s: &str| json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":s}});
    let events = round(&[
        text.clone(),
        delta("ready"),
        text,
        start(0, json!({"type":"text","text":"ready"})),
        delta("\n"),
        stop(0),
        end(),
    ]);
    assert!(events.iter().all(|e| !matches!(
        e.signal,
        RuntimeSignal::Error { .. } | RuntimeSignal::ToolCallStarted { .. }
    )));
    let text: String = events
        .iter()
        .filter_map(|event| match &event.signal {
            RuntimeSignal::TranscriptBlockDelta { delta, .. } => Some(delta.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "ready\n");
}

#[test]
fn stream_break_and_missing_block_close_have_distinct_causes() {
    let call = start(0, json!({"type":"tool_use","name":"read_file","id":"a"}));
    for (bytes, code) in [
        ("{", "incomplete_tool_arguments"),
        (r#"{"path":"a"}"#, "incomplete_response"),
    ] {
        let input = fragment(0, bytes);
        rejected(&[call.clone(), input.clone()], code);
        rejected(&[call.clone(), input, end()], "incomplete_tool_arguments");
    }
}
