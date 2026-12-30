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

fn write_bytes(root: &std::path::Path, protocol: ModelProtocol, content: &str) -> String {
    if content == EXACT {
        return patch(protocol, "change", content);
    }
    std::fs::write(root.join("wrong.rs"), content).unwrap();
    #[cfg(windows)]
    let args = json!({"command":"cmd","args":["/C","copy","/Y","/B","wrong.rs","a.rs"]});
    #[cfg(not(windows))]
    let args = json!({"command":"cp","args":["wrong.rs","a.rs"]});
    tool_reply(protocol, "change", "run_command", args)
}

async fn rejected(content: &str, reason: &str) {
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        std::fs::write(root.join(".vex/validate.toml"),
            "[[commands]]\nlabel='fixture'\nprogram='sh'\nargs=['-c','echo ran >> checks; echo error: wrong result; exit 7']\n").unwrap();
        let mut replies = vec![write_bytes(root, protocol, content)];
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

fn notice(prompt: &Value) -> &str {
    let message = prompt["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(message["role"], "user");
    let content = &message["content"];
    content
        .as_str()
        .or_else(|| content[0]["text"].as_str())
        .unwrap()
}

#[tokio::test]
async fn served_repairs_one_remaining_match_then_ends_at_once() {
    const PARTIAL: &str = "fn f(){let b=0;use_it(a);}\n";
    const NOTICE: &str =
        "Rename `a` to `b` in these lines, one line per edit:\n1: fn f(){let b=0;use_it(a);}";
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let replies = vec![
            patch(protocol, "partial", PARTIAL),
            done(protocol),
            tool_reply(protocol, "current", "read_file", json!({"path":"a.rs"})),
            patch(protocol, "repair", EXACT),
        ];
        let (prompts, frames) = scripted(root, protocol, input, replies).await;
        assert_eq!(prompts.len(), 4);
        let before = prompts[1]["messages"].as_array().unwrap();
        let retry = prompts[2]["messages"].as_array().unwrap();
        assert_eq!(&retry[..before.len()], before);
        assert_eq!(notice(&prompts[2]), NOTICE);
        assert!(notice(&prompts[2]).chars().count() <= 300);
        assert_eq!(
            prompts[3]["messages"]
                .to_string()
                .matches(NOTICE.replace('\n', "\\n").as_str())
                .count(),
            1
        );
        assert!(
            prompts[3]["messages"].as_array().unwrap().last().unwrap()["content"]
                .to_string()
                .contains("use_it(a)")
        );
        let completed: Vec<_> = frames
            .iter()
            .map(|f| &f["signal"])
            .filter(|s| s["type"] == "tool_call_completed")
            .map(|s| s["tool_name"].as_str().unwrap())
            .collect();
        assert_eq!(completed, ["apply_patch", "read_file", "apply_patch"]);
        assert_eq!(frames.last().unwrap()["signal"]["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            "checked\n"
        );
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), EXACT);
    }
}

#[tokio::test]
async fn served_stops_on_the_third_identical_failure() {
    const WRONG: &str = "fn f(){let b=1;use_it(b);}\n";
    const REASON: &str =
        "Change outside the requested rename at a.rs:1. Read the current lines before editing.";
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let replies = vec![
            write_bytes(root, protocol, WRONG),
            done(protocol),
            done(protocol),
            done(protocol),
        ];
        let (prompts, frames) = scripted(root, protocol, input, replies).await;
        assert_eq!(prompts.len(), 4);
        for (n, request) in prompts[2..].iter().enumerate() {
            assert_eq!(notice(request), REASON);
            assert_eq!(
                request["messages"].to_string().matches(REASON).count(),
                n + 1
            );
        }
        assert_failed(&frames, &format!("Check failed 3 times. {REASON}"));
        assert_eq!(
            frames
                .iter()
                .filter(|f| f["signal"]["type"] == "error")
                .count(),
            1
        );
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), WRONG);
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn retry_after_six_tool_rounds_keeps_the_task_notice_and_current_read() {
    use crate::test_support::{ENV_LOCK, EnvRestore};
    let guard = ENV_LOCK.lock().await;
    let _restore = ["VEX_CONTEXT_TOKENS", "VEX_MAX_API_MESSAGES"].map(|name| {
        let restore = EnvRestore::capture(&guard, name);
        guard.remove_var(name);
        restore
    });
    for protocol in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let mut replies = Vec::new();
        for n in 0..5 {
            let path = format!("notes-{n}.txt");
            std::fs::write(root.join(&path), format!("Earlier read {n}")).unwrap();
            replies.push(tool_reply(
                protocol,
                &format!("read{n}"),
                "read_file",
                json!({"path":path}),
            ));
        }
        replies.extend([
            patch(protocol, "partial", "fn f(){let b=0;use_it(a);}\n"),
            done(protocol),
            tool_reply(protocol, "current", "read_file", json!({"path":"a.rs"})),
            tool_reply(
                protocol,
                "repair",
                "edit_file",
                json!({"path":"a.rs","old_str":"use_it(a)","new_str":"use_it(b)"}),
            ),
        ]);
        let (prompts, frames) = scripted(root, protocol, input, replies).await;
        assert_eq!(prompts.len(), 9);
        for request in &prompts[7..] {
            let messages = request["messages"].as_array().unwrap();
            assert!(messages.len() <= 14 + usize::from(messages[0]["role"] == "system"));
            let sent = request["messages"].to_string();
            assert_eq!(sent.matches("Rename a to b in a.rs.").count(), 1);
            assert_eq!(sent.matches("Rename `a` to `b` in these lines").count(), 1);
            assert!(!sent.contains("Earlier read 0"));
        }
        let current = prompts[8]["messages"].as_array().unwrap().last().unwrap();
        assert!(current["content"].to_string().contains("use_it(a)"));
        assert_eq!(frames.last().unwrap()["signal"]["status"], "completed");
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), EXACT);
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            "checked\n"
        );
    }
}

#[tokio::test]
async fn dotted_file_names_use_the_declared_write_receipt() {
    for protocol in APIS {
        for (declared, tool_path) in [
            ("src/lib.rs", "./src/lib.rs"),
            ("./src/lib.rs", "src/lib.rs"),
        ] {
            let workspace = tempfile::tempdir().unwrap();
            let root = workspace.path();
            let input = declared_rename(root).replace("a.rs", declared);
            std::fs::create_dir(root.join("src")).unwrap();
            std::fs::rename(root.join("a.rs"), root.join("src/lib.rs")).unwrap();
            let edit = tool_reply(
                protocol,
                "rename",
                "edit_file",
                json!({"path":tool_path, "old_str":"let a=0;use_it(a)", "new_str":"let b=0;use_it(b)"}),
            );
            let (_, frames) = scripted(root, protocol, input, vec![edit]).await;
            assert_eq!(
                frames.last().unwrap()["signal"]["status"],
                "completed",
                "{frames:?}"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("src/lib.rs")).unwrap(),
                EXACT
            );
            assert_eq!(
                std::fs::read_to_string(root.join("checks")).unwrap(),
                "checked\n"
            );
        }
    }
}
