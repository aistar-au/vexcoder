use super::*;

// Windows Messages 919, 44a693b2, task-edit/1/tx_7_0001.
// Partial archive SHA-256 2875cd644eae969e21fee5eeec85f7e1ab0f4eaaad6dd5d724f4349a7494bf75.
#[tokio::test]
async fn messages_919_tx_7_0001_refuses_an_insert_before_approval() {
    let api = ModelProtocol::MessagesV1;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = "src/tools/operator/patch.rs";
    let task = declared_rename(root)
        .replace("a.rs", file)
        .replace("Rename a to b", "Rename had_end to ended")
        .replace("identifier='a'", "identifier='had_end'")
        .replace("replacement='b'", "replacement='ended'")
        .replace("function='f'", "function='patched'");
    let old = r"    let had_end = old.last().is_none_or(|line| line.ends_with('\n'));";
    let new = format!("{old}\n{}", old.replace("had_end", "ended"));
    let source = format!(
        "{}fn patched() {{\n{}{old}\n{}    let (mut next, mut open_end) = (0, !had_end);\n}}\n",
        "\n".repeat(31),
        "\n".repeat(6),
        "\n".repeat(8)
    );
    assert_eq!(source.lines().nth(38), Some(old));
    std::fs::create_dir_all(root.join("src/tools/operator")).unwrap();
    std::fs::write(root.join(file), &source).unwrap();
    let read = tool_reply(
        api,
        "tx_6_0001",
        "read_file",
        json!({"path":file,"offset":30,"limit":20}),
    );
    let edit = tool_reply(
        api,
        "tx_7_0001",
        "edit_file",
        json!({"path":file,"old_str":old,"new_str":new}),
    );
    // Keep the recorded round number. The sixth call supplies the current read.
    let mut replies = (1..6)
        .map(|n| {
            tool_reply(
                api,
                &format!("tx_{n}_0001"),
                "read_file",
                json!({"path":file,"offset":n,"limit":1}),
            )
        })
        .collect::<Vec<_>>();
    replies.extend([read, edit, done(api), done(api), done(api)]);
    let (_, frames) = scripted(root, api, task, replies).await;
    let signals: Vec<_> = frames.iter().map(|f| &f["signal"]).collect();
    assert!(
        !signals
            .iter()
            .any(|s| s["type"] == "approval_request" && s["tool_name"] == "edit_file"),
        "the added line reached approval"
    );
    assert_eq!(std::fs::read_to_string(root.join(file)).unwrap(), source);
    assert!(
        signals.iter().any(|s| s["type"] == "tool_call_failed"
            && s["tool_call_id"] == "tx_7_0001"
            && s["output"]
                .as_str()
                .unwrap()
                .starts_with("This edit adds a line at 40.")),
        "{signals:?}"
    );
    assert_eq!(signals.last().unwrap()["status"], "failed");
}
fn done(protocol: ModelProtocol) -> String {
    if protocol == ModelProtocol::ChatCompat {
        return "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"DONE\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into();
    }
    [
        json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"DONE"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}}),
        json!({"type":"message_stop"})
    ].into_iter().map(|frame|format!("data: {frame}\n\n")).collect()
}
