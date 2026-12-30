use super::*;

fn chunk(delta: Value) -> Value {
    json!({"choices":[{"index":0,"delta":delta}]})
}

fn call(index: usize, id: &str, arguments: &str) -> Value {
    json!({"index":index,"id":id,"type":"function","function":{"name":"read_file","arguments":arguments}})
}

fn finish(reason: &str) -> Value {
    json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]})
}

#[test]
fn interleaved_chat_fragments_preserve_first_binding_order_and_omit_continuation_identity() {
    let frames = round(&[
        chunk(json!({"tool_calls":[call(3,"first",r#"{"path":"#),call(1,"second","{")]})),
        chunk(json!({"tool_calls":[{"index":1,"function":{"arguments":r#""path":"b.rs"}"#}}]})),
        chunk(json!({"tool_calls":[{"index":3,"function":{"arguments":r#""a.rs"}"#}}]})),
        finish("tool_calls"),
        json!({"choices":[],"usage":{"prompt_tokens":8}}),
    ]);
    let calls = frames
        .iter()
        .filter_map(|frame| match (&frame.call_origin, &frame.signal) {
            (Some(CallOrigin::Native { id }), RuntimeSignal::ToolCallStarted { arguments, .. }) => {
                Some((id.as_str(), arguments["path"].as_str().unwrap()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls, [("first", "a.rs"), ("second", "b.rs")]);
}

#[test]
fn refusal_duplicate_id_and_early_eof_grant_no_call() {
    let first = chunk(json!({"tool_calls":[call(0,"a","{}")]}));
    let second = chunk(json!({"tool_calls":[call(1,"a","{}")]}));
    let refused = chunk(json!({"refusal":"denied"}));
    rejected(
        &[first.clone(), second, finish("tool_calls")],
        "invalid_tool_identity",
    );
    rejected(
        &[first.clone(), refused, finish("tool_calls")],
        "incomplete_response",
    );
    rejected(
        &[first.clone(), finish("content_filter")],
        "incomplete_response",
    );
    rejected(&[first.clone(), finish("length")], "cut_tool_call");
    rejected(&[first], "incomplete_response");
}

#[test]
fn written_round_retains_exact_visible_text_without_private_prefix() {
    let visible =
        "before <function=git_status>{}</function> and <function=git_diff>{}</function> after\n";
    let frames = round(&[
        chunk(json!({"content":format!("private </think>{visible}")})),
        finish("stop"),
    ]);
    assert!(!serde_json::to_string(&frames).unwrap().contains("private"));
    let calls = frames
        .iter()
        .filter_map(|frame| match &frame.call_origin {
            Some(CallOrigin::Written { text, .. }) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls.concat(), visible);
}

#[test]
fn provider_error_text_does_not_control_retry() {
    for code in ["cut_tool_call", "tool_call_in_text"] {
        let frames =
            round(&[json!({"type":"error","error":{"type":code,"message":"upstream error"}})]);
        let last = frames.last().unwrap();
        assert!(matches!(&last.signal, RuntimeSignal::Error{code:received,..} if received==code));
        assert!(last.recovery.is_none());
    }
}
