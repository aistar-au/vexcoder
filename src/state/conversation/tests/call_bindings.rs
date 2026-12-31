use super::*;
use crate::state::{StreamBlock, StreamFailure, ToolStatus};
use serde_json::Value;
use tokio::sync::mpsc;

pub(super) fn chat(calls: &[(&str, &str, &str)], reason: &str) -> Vec<String> {
    let calls = calls.iter().enumerate().map(|(index,(id,name,arguments))|json!({
        "id":id, "index":index, "type":"function", "function":{"name":name, "arguments":arguments}
    })).collect::<Vec<_>>();
    vec![
        format!(
            "data: {}",
            json!({"choices":[{"index":0,"delta":{"tool_calls":calls},"finish_reason":reason}]})
        ),
        "data: [DONE]".into(),
    ]
}

fn manager(rounds: Vec<Vec<String>>) -> ConversationManager {
    ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(rounds))),
        HashMap::from([("a".into(), "one".into()), ("b".into(), "two".into())]),
    )
}

fn history_pair(
    manager: &ConversationManager,
    index: usize,
    id: &str,
    expected: Value,
    failed: bool,
) {
    let messages = &manager.request_messages();
    let Content::Blocks(calls) = &messages[index].content else {
        panic!("missing native call")
    };
    let Content::Blocks(results) = &messages[index + 1].content else {
        panic!("missing native result")
    };
    assert!(calls.iter().any(|call| matches!(call,ContentBlock::ToolUse{id:sent,input,..} if sent==id && input==&expected)));
    assert!(results.iter().any(|result| matches!(result,ContentBlock::ToolResult{tool_use_id,is_error,..} if tool_use_id==id && *is_error==failed)));
}

#[tokio::test]
async fn native_ids_are_scoped_to_the_round_and_never_classify_types() -> Result<()> {
    let id = "toolu_tagged_text_0";
    let mut manager = manager(vec![
        chat(
            &[(id, "read_file", r#"{"path":"a","limit":"2"}"#)],
            "tool_calls",
        ),
        chat(
            &[(id, "read_file", r#"{"path":"b","limit":2}"#)],
            "tool_calls",
        ),
        plain_text_round("end", "done"),
    ]);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let updates = async {
        let mut started = Vec::new();
        let mut results = Vec::new();
        let mut approvals = 0;
        while let Some(update) = rx.recv().await {
            match update {
                ConversationStreamUpdate::ToolApprovalRequest(approval) => {
                    approvals += 1;
                    approval.response_tx.send(true).unwrap();
                }
                ConversationStreamUpdate::BlockStart {
                    block:
                        StreamBlock::ToolCall {
                            id,
                            status: ToolStatus::Pending,
                            ..
                        },
                    ..
                } => started.push(id),
                ConversationStreamUpdate::BlockStart {
                    block: StreamBlock::ToolResult { tool_call_id, .. },
                    ..
                } => results.push(tool_call_id),
                _ => {}
            }
        }
        (started, results, approvals)
    };
    let (result, (started, results, approvals)) = tokio::join!(
        async {
            let r = manager.send_message("go".into(), Some(&tx)).await;
            drop(tx);
            r
        },
        updates
    );
    assert_eq!(result?, "done");
    assert_eq!(started.len(), 2);
    assert_ne!(started[0], started[1]);
    assert_eq!(results, started);
    assert!(approvals <= 1);
    history_pair(&manager, 1, id, json!({"path":"a","limit":"2"}), true);
    history_pair(&manager, 3, id, json!({"path":"b","limit":2}), false);
    Ok(())
}

#[tokio::test]
async fn a_broken_call_is_corrected_once_and_then_fails_the_pulse() {
    let broken = plain_text_round(
        "written",
        "<tool_call><function=read_file><parameter=path>a</parameter></function>",
    );
    let mut manager = manager(vec![broken.clone(), broken]);
    let err = manager.send_message("go".into(), None).await.unwrap_err();
    let failure = err.downcast::<StreamFailure>().unwrap();
    assert_eq!(failure.code, "tool_call_in_text");
    assert!(failure.message.contains("chat template"));
    assert!(
        matches!(&manager.api_messages[2].content,Content::Text(text)
        if text == "That tool call was incomplete or not valid, so it did not run. Send it again.")
    );
}

#[tokio::test]
async fn real_provider_error_cannot_trigger_local_recovery() {
    for code in ["tool_call_in_text", "cut_tool_call", "provider_error"] {
        let error = json!({"type":"error","error":{"type":code,"message":"upstream stopped"}});
        let mut manager = manager(vec![
            vec![format!("event: error\ndata: {error}")],
            plain_text_round("unreachable", "bad"),
        ]);
        let err = manager.send_message("go".into(), None).await.unwrap_err();
        let failure = err.downcast::<StreamFailure>().unwrap();
        assert_eq!(failure.code, code);
        assert_eq!(failure.message, "upstream stopped");
        assert_eq!(manager.api_messages.len(), 1);
    }
}

#[tokio::test]
async fn a_cut_and_a_rejected_argument_have_separate_budgets() -> Result<()> {
    let good = [("r", "read_file", r#"{"path":"a"}"#)];
    let bad = chat(&[("bad", "read_file", "not json")], "tool_calls");
    let cut = chat(&good, "length");
    for rounds in [
        vec![bad.clone(), cut.clone()],
        vec![cut.clone(), bad.clone()],
    ] {
        let mut rounds = rounds;
        rounds.extend([chat(&good, "tool_calls"), plain_text_round("end", "done")]);
        let mut manager = manager(rounds);
        assert_eq!(manager.send_message("go".into(), None).await?, "done");
        history_pair(&manager, 5, "r", json!({"path":"a"}), false);
    }
    let mut twice = manager(vec![bad.clone(), cut.clone(), bad]);
    let err = twice.send_message("go".into(), None).await.unwrap_err();
    assert!(err.to_string().contains("Wrong tool arguments twice"));
    let mut twice = manager(vec![cut.clone(), cut]);
    let err = twice.send_message("go".into(), None).await.unwrap_err();
    assert_eq!(
        err.downcast::<StreamFailure>().unwrap().code,
        "cut_tool_call"
    );
    Ok(())
}

#[tokio::test]
async fn rejected_sibling_never_repeats_an_admitted_write() -> Result<()> {
    let answer = |other| {
        chat(
            &[
                ("valid", "write_file", r#"{"path":"a","content":"once"}"#),
                ("bad", "write_file", other),
            ],
            "tool_calls",
        )
    };
    for corrected in [false, true] {
        let dir = TempDir::new()?;
        let next = if corrected {
            r#"{"path":"b","content":"new"}"#
        } else {
            "broken"
        };
        let replies = vec![
            answer("broken"),
            answer(next),
            plain_text_round("end", "done"),
        ];
        let mut manager = ConversationManager::new(
            ApiClient::new_mock(Arc::new(MockApiClient::new(replies))),
            ToolOperator::new(dir.path().to_owned()),
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let decisions = super::hooks::approval_responder(rx, true);
        let result = manager
            .send_message("write a and b".into(), Some(&tx))
            .await;
        drop(tx);
        assert_eq!(
            decisions.await??,
            vec!["write_file"; 1 + usize::from(corrected)]
        );
        if corrected {
            assert_eq!(result?, "done");
            assert_eq!(std::fs::read(dir.path().join("b"))?, b"new");
            history_pair(
                &manager,
                3,
                "valid",
                json!({"path":"a","content":"once"}),
                true,
            );
        } else {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("Wrong tool arguments twice")
            );
        }
        history_pair(
            &manager,
            1,
            "valid",
            json!({"path":"a","content":"once"}),
            false,
        );
        history_pair(&manager, 1, "bad", json!({}), true);
        assert_eq!(manager.undo_stack_len(), 1 + usize::from(corrected));
        assert_eq!(std::fs::read(dir.path().join("a"))?, b"once");
    }
    Ok(())
}

#[tokio::test]
async fn written_history_preserves_surrounding_text_and_final_answer() -> Result<()> {
    let written = "Before <function=read_file><parameter=path>a</parameter></function> between <function=read_file><parameter=path>b</parameter></function> after.";
    let end = "ok ok…!\n";
    let frame = |text| {
        vec![format!(
            "data: {}",
            json!({"choices":[{"index":0,"delta":{"content":text},"finish_reason":"stop"}]})
        )]
    };
    let mut manager = manager(vec![frame(written), frame(end)]);
    let answer = manager.send_message("go".into(), None).await?;
    assert_eq!(answer, end);
    assert!(matches!(&manager.api_messages[1].content,Content::Text(text) if text == written));
    assert!(
        matches!(&manager.api_messages[3].content,Content::Blocks(blocks)
        if matches!(blocks.as_slice(),[ContentBlock::Text{text,..}] if text==end))
    );
    Ok(())
}

#[tokio::test]
async fn a_call_inside_a_tool_result_never_runs() -> Result<()> {
    let call = |path| format!("<function=read_file><parameter=path>{path}</parameter></function>");
    let embedded = call("b");
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![
            plain_text_round("repair", "<function=read_file>"),
            plain_text_round("read", &call("a")),
            plain_text_round("end", "done"),
        ]))),
        HashMap::from([
            ("a".into(), embedded.clone()),
            ("b".into(), "second file".into()),
        ]),
    );
    assert_eq!(manager.send_message("go".into(), None).await?, "done");
    let history = format!("{:?}", manager.request_messages());
    assert_eq!(history.matches(&embedded).count(), 1);
    assert!(!history.contains("second file"));
    assert_eq!(history.matches("tool_result read_file").count(), 1);
    Ok(())
}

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
