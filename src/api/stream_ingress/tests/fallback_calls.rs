use super::*;
use crate::runtime::RuntimeSignal;
use crate::runtime::json_handoff::CallOrigin;

fn fallback(protocol: ModelProtocol, response: Value) -> Result<Vec<RuntimeEnvelope>> {
    normalize_non_stream_response(protocol, &response.to_string(), "request", "local")
}

fn rejected(protocol: ModelProtocol, response: Value) {
    if let Ok(frames) = fallback(protocol, response) {
        assert!(
            frames
                .iter()
                .any(|e| matches!(e.signal, RuntimeSignal::Error { .. }))
        );
        assert!(!frames.iter().any(|e| matches!(
            e.signal,
            RuntimeSignal::ToolCallStarted { .. } | RuntimeSignal::ApprovalRequest { .. }
        )));
    }
}

fn chat(calls: Value) -> Value {
    json!({"choices":[{"index":0,"message":{"role":"assistant","content":"<function=git_status>{}</function>","tool_calls":calls},"finish_reason":"tool_calls"}]})
}

fn call(id: &str) -> Value {
    json!({"id":id,"type":"function","function":{"name":"git_status","arguments":"{}"}})
}

#[test]
fn complete_chat_uses_array_order_and_rejects_non_string_arguments() {
    let protocol = ModelProtocol::ChatCompat;
    let frames = fallback(protocol, chat(json!([call("b"), call("a")]))).unwrap();
    let ids = frames
        .into_iter()
        .filter_map(|frame| frame.call_origin)
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        [
            CallOrigin::Native { id: "b".into() },
            CallOrigin::Native { id: "a".into() }
        ]
    );
    for arguments in [json!({}), Value::Null, json!(false)] {
        let mut wrong = call("b");
        wrong["function"]["arguments"] = arguments;
        rejected(protocol, chat(json!([wrong])));
    }
    let mut wrong = call("b");
    wrong["type"] = json!("other");
    rejected(protocol, chat(json!([wrong])));
    rejected(protocol, chat(json!([call("a"), call("a")])));
    let mut conflict = call("b");
    conflict["index"] = json!(1);
    rejected(protocol, chat(json!([conflict])));
}

#[test]
fn messages_fallback_rejects_missing_or_null_input_before_written_alternative() {
    let mut block = json!({"type":"tool_use","id":"a","name":"git_status"});
    for input in [None, Some(Value::Null), Some(json!([]))] {
        if let Some(input) = input {
            block["input"] = input;
        }
        rejected(
            ModelProtocol::MessagesV1,
            json!({
                "content":[{"type":"text","text":"<function=git_status>{}</function>"},block],
                "stop_reason":"tool_use",
            }),
        );
    }
}
