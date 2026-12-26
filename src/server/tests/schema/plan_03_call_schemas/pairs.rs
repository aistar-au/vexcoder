//! The second argument closes first. Egress must still pair in start order.
use super::*;

const IDS: [&str; 2] = ["native-left", "native-right"];
fn pair(api: ModelProtocol, fallback: bool, equal: bool) -> String {
    let mut items = vec![];
    let inputs = [
        json!({"path":"a.rs","limit":2}),
        json!({"path":"a.rs","limit":if equal{2}else{1}}),
    ];
    let chat = api == ModelProtocol::ChatCompat;
    let mut blocks = vec![];
    for (id, input) in IDS.iter().zip(&inputs) {
        blocks.push(if chat {
            json!({"type":"function","id":id,"function":{"name":"read_file","arguments":input.to_string()}})
        }else{
            json!({"type":"tool_use","id":id,"name":"read_file","input":input})
        });
    }
    if fallback {
        return if chat{
            json!({"choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":blocks},"finish_reason":"tool_calls"}]})
        }else{
            json!({"id":"m","model":"m","type":"message","role":"assistant","content":blocks,"stop_reason":"tool_use"})
        }.to_string();
    }
    let choice = |call: Value| json!({"choices":[{"index":0,"delta":{"tool_calls":[call]}}]});
    if !chat {
        items.push(json!({"type":"message_start","message":{"id":"m","model":"m","role":"assistant","type":"message","content":[]}}));
    }
    for (index, mut block) in blocks.into_iter().enumerate() {
        if chat {
            block["index"] = json!(index);
            block["function"]["arguments"] = json!("{");
            items.push(choice(block));
        } else {
            block.as_object_mut().unwrap().remove("input");
            items.push(json!({"type":"content_block_start","index":index,"content_block":block}));
        }
    }
    for index in [1, 0] {
        let input = inputs[index].to_string();
        if chat {
            items.push(choice(
                json!({"index":index,"function":{"arguments":&input[1..]}}),
            ));
        } else {
            items.push(json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":input}}));
            items.push(json!({"type":"content_block_stop","index":index}));
        }
    }
    if chat {
        items.push(json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}));
        sse(items) + "data: [DONE]\n\n"
    } else {
        items.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}));
        items.push(json!({"type":"message_stop"}));
        sse(items)
    }
}

pub(super) async fn verify(api: ModelProtocol, fallback: bool) {
    for equal in [false, true] {
        let data = capture(api, fallback, pair(api, fallback, equal)).await;
        assert_eq!(
            (data.reads, data.requests.len()),
            (2, 2),
            "{api:?} fallback={fallback} equal={equal}: {:?}",
            data.frames
        );
        let starts = data.signals("tool_call_started");
        let results = data.signals("tool_call_completed");
        assert_eq!((starts.len(), results.len()), (2, 2));
        assert_ne!(starts[0]["tool_call_id"], starts[1]["tool_call_id"]);
        let messages = data.requests[1]["messages"].as_array().unwrap();
        let assistant = messages.iter().find(|m| m["role"] == "assistant").unwrap();
        for (index, id) in IDS.iter().enumerate() {
            let expected = if index == 0 || equal {
                OUTPUT
            } else {
                "(showing lines 1-1 of 3)\n    1\tα"
            };
            assert_eq!(
                results[index]["tool_call_id"],
                starts[index]["tool_call_id"]
            );
            assert_eq!(results[index]["output"], expected);
            let result = if api == ModelProtocol::MessagesV1 {
                assert_eq!(assistant["content"][index]["id"], *id);
                let result = &messages.last().unwrap()["content"][index];
                assert_eq!(result["tool_use_id"], *id);
                result
            } else {
                assert_eq!(assistant["tool_calls"][index]["id"], *id);
                let result = &messages[messages.len() - 2 + index];
                assert_eq!(result["tool_call_id"], *id);
                result
            };
            let chars = expected.chars().count();
            let lines = expected.lines().count();
            let expected_history = if index == 1 && equal {
                format!("No changes since last read of a.rs ({chars} chars, {lines} lines).")
            } else {
                let summary = if index == 0 {
                    format!("{chars} chars, {lines} lines")
                } else {
                    format!(
                        "content changed ({} chars/{} lines -> {chars} chars/{lines} lines)",
                        OUTPUT.chars().count(),
                        OUTPUT.lines().count()
                    )
                };
                format!(
                    "Read a.rs: {summary}. Snapshot included below for model context.\nContent for model context:\n--- a.rs ---\n{expected}\n--- end a.rs ---"
                )
            };
            assert_eq!(result["content"], expected_history, "{result}");
        }
    }
}

#[tokio::test]
async fn approved_identity_is_bound_to_its_own_start_and_resolution() {
    // A blocked write grants no effect. The fixture answers each approval with a denial.
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let raw = reply(
            api,
            false,
            "",
            Some(r#"{"path":"a.rs","content":"blocked"}"#),
            false,
        )
        .replace("read_file", "write_file");
        let data = capture(api, false, raw).await;
        let frame = |kind: &str| {
            data.frames
                .iter()
                .find(|v| v["signal"]["type"] == kind)
                .unwrap_or_else(|| panic!("{kind} missing: {:?}", data.frames))
        };
        let start = frame("tool_call_started");
        let approval = frame("approval_request");
        let resolution = frame("approval_resolved");
        assert_eq!(approval["parent_frame_id"], start["frame_id"]);
        assert_eq!(resolution["parent_frame_id"], approval["frame_id"]);
        assert_eq!(resolution["request_id"], approval["request_id"]);
        assert_eq!(resolution["signal"]["approved"], false);
        assert_eq!(
            frame("tool_call_failed")["signal"]["tool_call_id"],
            start["signal"]["tool_call_id"]
        );
    }
}
