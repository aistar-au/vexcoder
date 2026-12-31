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

async fn visible_read_requests(
    api: ModelProtocol,
    edit: bool,
    steps: &[(usize, usize)],
) -> Vec<String> {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let source: String = (1..=700)
        .map(|n| format!("let line_{n} = {n}; // value {n} for the read test\n"))
        .collect();
    std::fs::write(root.join("a.rs"), source).unwrap();
    let input = if edit {
        "[task]\nintent=\"edit\"\ninstruction=\"Repair a.rs.\""
    } else {
        "Show the contents of a.rs."
    };
    let mut replies: Vec<_> = steps
        .iter()
        .enumerate()
        .map(|(i, &(offset, limit))| {
            let id = format!("step-{i}");
            if offset == 0 {
                tool_reply(
                    api,
                    &id,
                    "edit_file",
                    json!({"path":"a.rs","old_str":"missing","new_str":"changed"}),
                )
            } else {
                tool_reply(
                    api,
                    &id,
                    "read_file",
                    json!({"path":"a.rs","offset":offset,"limit":limit}),
                )
            }
        })
        .collect();
    if edit {
        replies.push(tool_reply(
            api,
            "finish",
            "edit_file",
            json!({"path":"a.rs","old_str":"let line_1 = 1;","new_str":"let line_1 = 2;"}),
        ));
    }
    replies.push(done(api));
    let (requests, _) = run(root, api, input.into(), replies).await;
    requests.iter().map(Value::to_string).collect()
}

fn visible_nudges(requests: &[String]) -> Vec<usize> {
    requests
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.contains("The text is already in view.").then_some(i + 1))
        .collect()
}

#[tokio::test]
async fn visible_reads_across_a_cut_send_one_reminder() {
    for api in APIS {
        let requests = visible_read_requests(
            api,
            true,
            &[
                (1, 12),
                (2, 3),
                (4, 2),
                (80, 50),
                (140, 50),
                (200, 50),
                (260, 50),
                (440, 50),
                (441, 2),
                (443, 2),
            ],
        )
        .await;
        assert!(
            requests[..9]
                .iter()
                .any(|r| r.contains("removed to make room")),
            "{api:?}"
        );
        assert_eq!(visible_nudges(&requests), [10], "{api:?}");
    }
}

#[tokio::test]
async fn visible_reads_exclude_a_page_that_left_the_prompt() {
    for api in APIS {
        let requests = visible_read_requests(
            api,
            true,
            &[
                (1, 12),
                (2, 3),
                (4, 2),
                (80, 50),
                (140, 50),
                (200, 50),
                (260, 50),
                (320, 50),
                (380, 50),
                (440, 50),
                (5, 2),
            ],
        )
        .await;
        assert!(!requests[10].contains("let line_5 ="), "{api:?}");
        assert!(requests[11].contains("let line_5 ="), "{api:?}");
        assert!(visible_nudges(&requests).is_empty(), "{api:?}");
    }
}

#[tokio::test]
async fn visible_reads_restart_after_an_edit_call() {
    for api in APIS {
        let requests = visible_read_requests(
            api,
            true,
            &[(1, 12), (2, 2), (3, 2), (0, 0), (4, 2), (5, 2), (6, 2)],
        )
        .await;
        assert_eq!(visible_nudges(&requests), [8], "{api:?}");
    }
}

#[tokio::test]
async fn visible_reads_leave_questions_unchanged() {
    for api in APIS {
        let requests = visible_read_requests(api, false, &[(1, 12), (2, 2), (3, 2), (4, 2)]).await;
        assert!(visible_nudges(&requests).is_empty());
        assert!(!requests[4].contains("answer now"));
    }
}

// Duet carriage-find Messages 901 on f2b62b6f received the early reminder
// but the loop guard ended the attempt without its usual warning.
async fn check_warning_after_visible_reads(api: ModelProtocol) {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    let mut replies: Vec<_> = [4, 3, 2, 1, 1, 1]
        .into_iter()
        .enumerate()
        .map(|(i, limit)| {
            tool_reply(
                api,
                &format!("read-{i}"),
                "read_file",
                json!({"path":"a.rs","offset":1,"limit":limit}),
            )
        })
        .collect();
    replies.push(tool_reply(
        api,
        "finish",
        "edit_file",
        json!({"path":"a.rs","old_str":"fn f(){let a=0;use_it(a);}","new_str":EXACT.trim_end()}),
    ));
    let (requests, frames) = run(root, api, input, replies).await;
    let prompts: Vec<_> = requests.iter().map(Value::to_string).collect();
    assert_eq!(visible_nudges(&prompts), [5, 7]);
    assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), EXACT);
    assert_eq!(frames.last().unwrap()["status"], "completed");
}

#[tokio::test]
async fn visible_reads_keep_the_loop_warning_on_chat() {
    check_warning_after_visible_reads(ModelProtocol::ChatCompat).await;
}

#[tokio::test]
async fn visible_reads_keep_the_loop_warning_on_messages() {
    check_warning_after_visible_reads(ModelProtocol::MessagesV1).await;
}
