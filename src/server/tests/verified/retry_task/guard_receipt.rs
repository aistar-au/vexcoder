use super::*;

// Cloud Messages 942 on 565ae66f. A repeated call must have its own result
// before the next attempt starts, even when the final file is exact.
#[tokio::test]
async fn loop_guard_records_each_result_before_the_next_call() {
    for api in APIS {
        for tool in ["apply_patch", "read_file"] {
            let workspace = tempfile::tempdir().unwrap();
            let root = workspace.path();
            let input = declared_rename(root);
            let args = if tool == "read_file" {
                json!({"path":"a.rs"})
            } else {
                json!({"path":"a.rs","content":"wrong"})
            };
            let mut replies: Vec<_> = (0..if tool == "read_file" { 3 } else { 2 })
                .map(|i| tool_reply(api, &format!("again-{i}"), tool, args.clone()))
                .collect();
            replies.push(tool_reply(
                api,
                "fresh",
                "read_file",
                json!({"path":"a.rs","offset":1,"limit":3}),
            ));
            replies.push(tool_reply(
                api,
                "finish",
                "apply_patch",
                json!({"path":"a.rs","content":EXACT}),
            ));
            let mut config = Config::default_for_tui();
            config.working_dir = root.into();
            config.api_client.read_profile.targeted = tool != "read_file";
            let (_, frames) = scripted(config, api, input, replies).await;
            let mut open = None;
            let mut guards = 0;
            for s in &frames {
                let id = &s["tool_call_id"];
                match s["type"].as_str().unwrap() {
                    "tool_call_started" => {
                        assert!(
                            open.is_none(),
                            "{api:?} {tool}: {open:?} still pending at {id}"
                        );
                        open = Some(id);
                    }
                    "tool_call_completed" | "tool_call_failed" => {
                        assert_eq!(open.take(), Some(id));
                        assert_ne!(s["output"], "Call ended without a result");
                        if s["output"] == "Not run. The same call was already answered." {
                            guards += 1;
                        }
                    }
                    "pulse_end" => assert!(open.is_none()),
                    _ => {}
                }
            }
            assert_eq!(guards, if tool == "read_file" { 2 } else { 1 });
            assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), EXACT);
        }
    }
}

async fn after_repeated_reads(api: ModelProtocol, edit: bool) -> String {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    std::fs::write(root.join("a.rs"), "fn f() {}\n").unwrap();
    let input = if edit {
        "[task]\nintent=\"edit\"\ninstruction=\"Repair the function in a.rs.\"".to_owned()
    } else {
        "Show the function in a.rs.".to_owned()
    };
    let mut replies: Vec<_> = (0..3)
        .map(|i| {
            tool_reply(
                api,
                &format!("read-{i}"),
                "read_file",
                json!({"path":"a.rs"}),
            )
        })
        .collect();
    if edit {
        replies.push(tool_reply(
            api,
            "change",
            "edit_file",
            json!({"path":"a.rs","old_str":"fn f() {}","new_str":"fn f() { return; }"}),
        ));
    }
    replies.push(done(api));
    let (requests, _) = run(root, api, input, replies).await;
    requests[3].to_string()
}

#[tokio::test]
async fn repeated_reads_in_an_edit_request_the_change() {
    for api in APIS {
        let text = after_repeated_reads(api, true).await;
        assert!(
            text.contains(
                "The text is already in view. Make the edit now with edit_file or apply_patch."
            ),
            "{api:?} {text}"
        );
        assert!(!text.contains("answer now"));
    }
}

#[tokio::test]
async fn repeated_reads_in_a_question_request_the_answer() {
    for api in APIS {
        let text = after_repeated_reads(api, false).await;
        assert!(
            text.contains("Use existing tool results to answer now."),
            "{api:?} {text}"
        );
        assert!(!text.contains("Make the edit now"));
    }
}
