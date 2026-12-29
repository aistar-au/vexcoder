use super::*;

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

fn patch(protocol: ModelProtocol, id: &str, content: &str) -> String {
    tool_reply(
        protocol,
        id,
        "apply_patch",
        json!({"path":"a.rs","content":content}),
    )
}

fn assert_failed(frames: &[Value], reason: &str) {
    assert_eq!(
        frames.last().unwrap()["signal"]["status"],
        "failed",
        "{frames:?}"
    );
    let error = &frames[frames.len() - 2]["signal"];
    assert_eq!(error["type"], "error", "{error}");
    assert_eq!(error["code"], "verification_failed");
    assert_eq!(error["recoverable"], false);
    assert!(
        error["message"].as_str().unwrap().contains(reason),
        "{error}"
    );
    assert!(!frames.iter().any(|f| {
        f["signal"]["line"]
            .as_str()
            .is_some_and(|s| s.contains("Validation passed."))
    }));
}

async fn rejected(content: &str, reason: &str) {
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        std::fs::write(root.join(".vex/validate.toml"),
            "[[commands]]\nlabel='fixture'\nprogram='sh'\nargs=['-c','echo ran >> checks; echo error: wrong result; exit 7']\n").unwrap();
        let mut replies = vec![patch(protocol, "change", content)];
        replies.extend(vec![done(protocol); if content == EXACT { 2 } else { 3 }]);
        let (_, frames) = scripted(root, protocol, input, replies).await;
        assert_failed(&frames, reason);
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), content);
        if content == EXACT {
            assert_eq!(
                std::fs::read_to_string(root.join("checks")).unwrap(),
                "ran\n"
            );
        } else {
            assert!(!root.join("checks").exists());
        }
    }
}

#[tokio::test]
async fn served_rejects_wrong_bytes() {
    rejected(
        "fn f(){let b=1;use_it(b);}\n",
        "Change outside the requested rename at a.rs:1.",
    )
    .await;
}

#[tokio::test]
async fn served_fails_on_validation_error() {
    rejected(
        EXACT,
        "Exit 7. 1 check failed. fixture. error: wrong result",
    )
    .await;
}
