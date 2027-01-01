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
