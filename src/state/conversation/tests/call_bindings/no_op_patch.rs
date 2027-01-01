use super::*;

#[tokio::test]
async fn no_op_patch_shows_the_unmarked_change_before_approval() -> Result<()> {
    // Windows #510 range Messages 901, task-edit/1/tx_18_0001 (8192 cold).
    // The changed line was context. The two marked lines were identical.
    let original = "fn value() {\n    old();\n    other();\n}\n";
    for (patch, wanted) in [
        (
            "@@\n fn value() {\n     new();\n-    other();\n+    other();\n }",
            "-    old();\n+    new();",
        ),
        (
            "@@\n fn value() {\n     old();\n     new();\n     other();\n }",
            "     old();\n+    new();\n     other();",
        ),
        (
            "@@\n fn value() {\n     old();\n     other();\n }",
            "only copied lines",
        ),
    ] {
        let dir = TempDir::new()?;
        let file = dir.path().join("a.rs");
        std::fs::write(&file, original)?;
        let rejected = json!({"path":"a.rs","patch":patch}).to_string();
        let corrected = json!({"path":"a.rs","patch":"@@\n-    old();\n+    new();"}).to_string();
        let replies = vec![
            chat(&[("r", "read_file", r#"{"path":"a.rs"}"#)], "tool_calls"),
            chat(&[("bad", "apply_patch", &rejected)], "tool_calls"),
            chat(&[("ok", "apply_patch", &corrected)], "tool_calls"),
            plain_text_round("end", "done"),
        ];
        let mut manager = ConversationManager::new(
            ApiClient::new_mock(Arc::new(MockApiClient::new(replies))).with_read_profile(
                crate::config::ReadProfile {
                    targeted: true,
                    ..Default::default()
                },
            ),
            ToolOperator::new(dir.path().to_owned()),
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let decisions = super::hooks::approval_responder(rx, true);
        let result = manager.send_message("edit a.rs".into(), Some(&tx)).await;
        drop(tx);
        assert_eq!(decisions.await??, vec!["apply_patch"]);
        assert_eq!(result?, "done");
        assert_eq!(
            std::fs::read_to_string(&file)?,
            original.replace("old", "new")
        );
        let Content::Blocks(results) = &manager.request_messages()[4].content else {
            panic!()
        };
        let ContentBlock::ToolResult {
            content, is_error, ..
        } = &results[0]
        else {
            panic!()
        };
        assert!(
            *is_error && content.contains("changes nothing") && content.contains(wanted),
            "{content}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn no_op_patch_repeated_insertion_goes_through_approval() -> Result<()> {
    // #510 Windows Messages 1108, b7b9cecf, task-edit/1/tx_2_0001.
    let original = "fn value() {\n    open();\n    close();\n}\n";
    let patch = "@@ -1,4 +1,5 @@\n fn value() {\n     open();\n     write();\n     close();\n }";
    for allow in [true, false] {
        let dir = TempDir::new()?;
        let file = dir.path().join("a.rs");
        std::fs::write(&file, original)?;
        let args = json!({"path":"a.rs","patch":patch}).to_string();
        let replies = vec![
            chat(&[("r", "read_file", r#"{"path":"a.rs"}"#)], "tool_calls"),
            chat(&[("first", "apply_patch", &args)], "tool_calls"),
            chat(&[("again", "apply_patch", &args)], "tool_calls"),
            plain_text_round("end", "done"),
        ];
        let mut manager = ConversationManager::new(
            ApiClient::new_mock(Arc::new(MockApiClient::new(replies))).with_read_profile(
                crate::config::ReadProfile {
                    targeted: true,
                    ..Default::default()
                },
            ),
            ToolOperator::new(dir.path().to_owned()),
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let decisions = super::hooks::approval_responder(rx, allow);
        let result = manager
            .send_message_with_policy(
                "Insert write() before close() in a.rs.".into(),
                Some(&tx),
                PulseToolPolicy::EditLoop { read_only: false },
                None,
            )
            .await;
        drop(tx);
        assert_eq!(decisions.await??, vec!["apply_patch"], "{result:?}");
        let expected = if allow {
            original.replace("    close", "    write();\n    close")
        } else {
            original.into()
        };
        assert_eq!(std::fs::read_to_string(&file)?, expected);
        if allow {
            assert_eq!(result?, "done");
        }
    }
    Ok(())
}

#[tokio::test]
async fn second_refusal_delivers_one_first_concrete_patch() -> Result<()> {
    // #510. Use the unmarked replacement shape of task-edit/1/tx_18_0001
    // after a separate no-op. The supplied correction still needs approval.
    let original = "begin\nold\nend\n";
    let copy = "@@\n begin\n old\n end";
    let unmarked = "@@\n begin\n new\n end";
    let corrected = "@@\n-old\n+new";
    for messages in [true, false] {
        for (first, second, third, success) in [
            (copy, unmarked, corrected, true),
            (copy, unmarked, unmarked, false),
            (copy, copy, corrected, false),
            (unmarked, unmarked, corrected, false),
        ] {
            let dir = TempDir::new()?;
            let file = dir.path().join("a.rs");
            std::fs::write(&file, original)?;
            let call = |id: &str, name: &str, args: Value| {
                if messages {
                    crate::runtime::edit_loop::tests::readback::call(id, name, args)
                } else {
                    chat(&[(id, name, &args.to_string())], "tool_calls")
                }
            };
            let patch =
                |id, text: &str| call(id, "apply_patch", json!({"path":"a.rs","patch":text}));
            let replies = vec![
                call("r", "read_file", json!({"path":"a.rs"})),
                patch("first", first),
                patch("second", second),
                patch("third", third),
                plain_text_round("end", "done"),
            ];
            let mut manager = ConversationManager::new(
                ApiClient::new_mock(Arc::new(MockApiClient::new(replies))).with_read_profile(
                    crate::config::ReadProfile {
                        targeted: true,
                        ..Default::default()
                    },
                ),
                ToolOperator::new(dir.path().to_owned()),
            );
            let (tx, rx) = mpsc::unbounded_channel();
            let decisions = super::hooks::approval_responder(rx, true);
            let result = manager
                .send_message_with_policy(
                    "Edit a.rs".into(),
                    Some(&tx),
                    PulseToolPolicy::EditLoop { read_only: false },
                    None,
                )
                .await;
            drop(tx);
            let approved = decisions.await??;
            if success {
                assert_eq!(result?, "done");
                assert_eq!(approved, ["apply_patch"]);
                let Content::Blocks(results) = &manager.request_messages()[6].content else {
                    panic!()
                };
                assert!(
                    matches!(&results[0], ContentBlock::ToolResult{content,is_error:true,..} if content.contains("-old\n+new"))
                );
                assert_eq!(std::fs::read_to_string(&file)?, "begin\nnew\nend\n");
            } else {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("Wrong tool arguments twice")
                );
                assert!(approved.is_empty());
                assert_eq!(std::fs::read_to_string(&file)?, original);
            }
        }
    }
    Ok(())
}
