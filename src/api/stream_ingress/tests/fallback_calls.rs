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

#[test]
fn plan_05_visibility_logs_counts_without_provider_strings() {
    use crate::test_support::{ENV_LOCK, EnvRestore};
    let lock = ENV_LOCK.blocking_lock();
    let _enable = EnvRestore::capture(&lock, "VEX_DEBUG_PAYLOAD");
    let _path = EnvRestore::capture(&lock, "VEX_API_LOG_PATH");
    let log = tempfile::NamedTempFile::new().unwrap();
    lock.set_var("VEX_DEBUG_PAYLOAD", "1");
    lock.set_var("VEX_API_LOG_PATH", log.path());
    log_non_stream_response_shape(
        ModelProtocol::MessagesV1,
        &json!({"content":[{"type":"text","text":"other"}]}),
        "other",
        "https://example.invalid/other",
    );
    let url = "https://example.invalid/fallback-shape";
    let marker = "PRIVATE_DIAGNOSTIC";
    let chat = json!({"choices":[{"message":{"reasoning_content":marker,"content":null,"tool_calls":[{"function":{"arguments":{}}}]},"finish_reason":marker}]});
    let messages = json!({"content":[{"type":"text","text":marker},{"type":"tool_use","input":{}}],"stop_reason":marker});
    for (protocol, body) in [
        (ModelProtocol::MessagesV1, messages),
        (ModelProtocol::ChatCompat, chat),
    ] {
        log_non_stream_response_shape(protocol, &body, "private-test", url);
    }
    let error = serde_json::from_str::<usize>(&json!(marker).to_string()).unwrap_err();
    crate::api::logging::emit_sse_parse_error(
        Some(marker),
        &json!({(marker):true}).to_string(),
        &error,
    );
    let records = std::fs::read_to_string(log.path()).unwrap();
    assert!(!records.contains(marker));
    let rows = records
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|row| row["url"] == url)
        .collect::<Vec<_>>();
    let find = |key: &str| rows.iter().find(|r| r[key] == 1).unwrap();
    assert_eq!(find("text_block_count")["tool_use_input_object_count"], 1);
    assert_eq!(
        find("reasoning_choice_count")["tool_argument_object_count"],
        1
    );
    assert_eq!(
        find("null_content_choice_count")["tool_only_choice_count"],
        0
    );
    assert!(records.contains("api.sse_parse_failed"));
}
