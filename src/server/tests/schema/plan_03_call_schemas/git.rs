//! Map the two identities through a real staged diff. The working copy differs from the index.
use super::*;

const STAGED: &str = r#"{"cached":true,"path":"a.rs"}"#;

async fn staged(api: ModelProtocol, fallback: bool, wire: String) -> fixture::Capture {
    fixture::capture_change(
        api,
        fallback,
        wire,
        "base\n",
        "unstaged only\n",
        fixture::Action::StagedDiff,
        Some("staged-diff"),
    )
    .await
}

fn assert_links(api: ModelProtocol, data: &fixture::Capture) {
    let starts = data.signals("tool_call_started");
    let results = data.signals("tool_call_completed");
    assert_eq!(
        (starts.len(), results.len(), data.requests.len()),
        (1, 1, 2),
        "{:?}",
        data.frames
    );
    let start = starts[0];
    assert_eq!(start["tool_name"], "git_diff");
    assert_eq!(start["arguments"], json!({"cached":true,"path":"a.rs"}));
    assert_eq!(start["tool_call_id"], "tx_1_0001");
    assert_eq!(start["tool_call_id"], results[0]["tool_call_id"]);
    let output = results[0]["output"].as_str().unwrap();
    assert!(
        output.contains("+staged only") && !output.contains("unstaged only"),
        "{output}"
    );
    let messages = data.requests[1]["messages"].as_array().unwrap();
    let assistant = messages.iter().find(|m| m["role"] == "assistant").unwrap();
    let last = messages.last().unwrap();
    let (id, name, arguments, reply_id, text) = if api == ModelProtocol::MessagesV1 {
        let call = &assistant["content"][0];
        let result = &last["content"][0];
        (
            &call["id"],
            &call["name"],
            call["input"].clone(),
            &result["tool_use_id"],
            &result["content"],
        )
    } else {
        let call = &assistant["tool_calls"][0];
        let function = &call["function"];
        (
            &call["id"],
            &function["name"],
            serde_json::from_str::<Value>(function["arguments"].as_str().unwrap()).unwrap(),
            &last["tool_call_id"],
            &last["content"],
        )
    };
    assert_eq!(id, ID);
    assert_eq!(reply_id, id);
    assert_ne!(id, &start["tool_call_id"]);
    assert_eq!(name, &start["tool_name"]);
    assert_eq!(arguments, start["arguments"]);
    assert_eq!(text.as_str().unwrap().split_once('\n').unwrap().1, output);
}

#[tokio::test]
async fn provider_and_canonical_git_pairs_are_independent() {
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        for fallback in [false, true] {
            let wire =
                reply(api, fallback, "", Some(STAGED), false).replace("read_file", "git_diff");
            assert_links(api, &staged(api, fallback, wire).await);
        }
    }
}

fn fragments(api: ModelProtocol, parts: &[&str], finish: bool) -> String {
    let mut frames = vec![];
    if api == ModelProtocol::ChatCompat {
        for (i, part) in parts.iter().enumerate() {
            let call = if i == 0 {
                json!({"index":0,"id":ID,"type":"function","function":{"name":"git_diff","arguments":part}})
            } else {
                json!({"index":0,"function":{"arguments":part}})
            };
            frames.push(json!({"choices":[{"index":0,"delta":{"tool_calls":[call]}}]}));
        }
        if finish {
            frames.push(json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}));
        }
    } else {
        frames.push(json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}));
        frames.push(json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":ID,"name":"git_diff","input":{}}}));
        for part in parts {
            frames.push(json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":part}}));
        }
        if finish {
            frames.push(json!({"type":"content_block_stop","index":0}));
            frames.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}));
            frames.push(json!({"type":"message_stop"}));
        }
    }
    sse(frames)
}

#[tokio::test]
async fn fragmented_staged_diff_runs_once_only_after_the_reply_ends() {
    for api in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        let pieces = [&STAGED[..1], &STAGED[1..12], &STAGED[12..24], &STAGED[24..]];
        let data = staged(api, false, fragments(api, &pieces, true)).await;
        assert_links(api, &data);
        let mut broken = fragments(api, &pieces[..2], false);
        broken.pop();
        for wire in [
            broken,
            fragments(api, &pieces[..2], false),
            fragments(api, &pieces, false),
        ] {
            let data = staged(api, false, wire).await;
            assert_eq!(data.attempts, [(true, false)], "{api:?}");
            for kind in [
                "tool_call_started",
                "tool_call_completed",
                "approval_request",
            ] {
                assert!(data.signals(kind).is_empty(), "{api:?}: {:?}", data.frames);
            }
            assert_eq!(data.signals("error").len(), 1, "{:?}", data.frames);
            assert_eq!(data.frames.last().unwrap()["signal"]["status"], "failed");
        }
    }
}
