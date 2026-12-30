use super::*;

const SHORT: &str = "Rename `a` to `b` in these lines, one line per edit:";
const BOTH: &str = "2:     let a=0;\n3:     use_it(a);";
const SOURCE: &str = "fn f(){\n    let a=0;\n    use_it(a);\n}\n";
const APIS: [ModelProtocol; 2] = [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1];

fn edit(api: ModelProtocol, id: &str, old: &str, new: &str) -> String {
    tool_reply(
        api,
        id,
        "edit_file",
        json!({"path":"a.rs","old_str":old,"new_str":new}),
    )
}

fn result(request: &Value) -> &str {
    let content = &request["messages"].as_array().unwrap().last().unwrap()["content"];
    content
        .as_str()
        .or_else(|| content[0]["content"].as_str())
        .unwrap()
}

#[tokio::test]
async fn refused_edit_lists_the_remaining_lines() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), SOURCE).unwrap();
        let replies = vec![
            edit(api, "missing", "let a=1;", "let b=1;"),
            edit(api, "same", "let a=0;", "let a=0;"),
            edit(api, "there", "let b=0;", "let a=0;"),
            edit(
                api,
                "finish",
                "let a=0;\n    use_it(a);",
                "let b=0;\n    use_it(b);",
            ),
        ];
        let (requests, signals) = run(root, api, task, replies).await;
        for (i, request) in requests[1..].iter().enumerate() {
            let listed = if i == 0 {
                BOTH
            } else {
                BOTH.lines().next().unwrap()
            };
            let view = user_text(request);
            let reason = [
                "old_str was not found in a.rs.",
                "old_str and new_str are identical.",
                "This change may already be in a.rs at line 2.",
            ][i];
            assert!(
                view.contains(&format!("{reason}\n{SHORT}")),
                "{api:?} {view}"
            );
            assert!(!view.contains("are apart."));
            assert!(
                view.ends_with(&format!("{SHORT}\n{listed}")),
                "{api:?} {view}"
            );
            assert_eq!(view.matches(SHORT).count(), 1);
            assert!(!request.to_string().contains("Nothing changed"));
            assert_eq!(
                request["messages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|m| m["role"] == "assistant")
                    .count(),
                0
            );
        }
        let refused: Vec<_> = signals
            .iter()
            .filter(|s| s["type"] == "tool_call_failed")
            .collect();
        assert_eq!(refused.len(), 3, "{signals:?}");
        assert_eq!(signals.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn partial_edit_and_retry_show_only_unfinished_lines() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), SOURCE).unwrap();
        let replies = vec![
            edit(api, "start", "let a=0;", "let b=0;"),
            done(api),
            tool_reply(api, "r", "read_file", json!({"path":"a.rs"})),
            edit(api, "finish", "use_it(a);", "use_it(b);"),
        ];
        let (requests, signals) = run(root, api, task, replies).await;
        let notice = format!("{SHORT}\n3:     use_it(a);");
        let output = result(&requests[1]);
        assert!(
            output.starts_with("Updated snippet") && output.ends_with(&notice),
            "{api:?} {output:?}"
        );
        assert!(
            user_text(&requests[2]).ends_with(&notice),
            "{}",
            user_text(&requests[2])
        );
        assert_eq!(signals.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn notice_prefers_old_str_then_declaration_order() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let mut task = declared_rename(root).replace("in a.rs.", "and c to d in a.rs.");
        task.push_str("\n[[task.bindings]]\nfile='a.rs'\nidentifier='c'\nreplacement='d'\nscope={function='f'}");
        std::fs::write(root.join("a.rs"), "fn f(){\nlet c=1;\nlet a=0;\n}\n").unwrap();
        let replies = vec![
            edit(api, "miss_c", "let c=3;", "let d=3;"),
            edit(api, "miss", "let cat=3;", "let dog=3;"),
            edit(api, "first", "let a=0;", "let b=0;"),
            edit(api, "next", "let c=1;", "let d=1;"),
        ];
        let (requests, _) = run(root, api, task, replies).await;
        let second = "Rename `c` to `d` in these lines, one line per edit:\n2: let c=1;";
        assert!(
            user_text(&requests[1]).ends_with(second),
            "{}",
            user_text(&requests[1])
        );
        assert!(user_text(&requests[2]).ends_with(&format!("{SHORT}\n3: let a=0;")));
        assert!(result(&requests[3]).ends_with(second));
    }
}

#[tokio::test]
async fn cut_off_notice_keeps_three_distinct_lines_and_the_name() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        let line = format!(
            "    /*{}*/ use_it(a, a); // {}\n",
            "é".repeat(120),
            "x".repeat(120)
        );
        std::fs::write(
            root.join("a.rs"),
            format!("fn f(){{\n{}}}\n", line.repeat(4)),
        )
        .unwrap();
        let (requests, _) = run(root, api, task, vec![cut::cut_edit(api); 3]).await;
        let text = user_text(&requests[1]);
        let notice = text.strip_prefix("Rename a to b in a.rs.\n").unwrap();
        assert!(notice.contains(SHORT), "{api:?} {notice}");
        assert!(notice.chars().count() <= 300);
        let listed: Vec<_> = notice.split(SHORT).last().unwrap().trim().lines().collect();
        assert_eq!(listed.len(), 3);
        assert_eq!(listed, ["2", "3", "4"]);
    }
}

#[tokio::test]
async fn cut_off_keeps_the_completed_old_str_for_selection_only() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let mut task = declared_rename(root).replace("in a.rs.", "and c to d in a.rs.");
        task.push_str("\n[[task.bindings]]\nfile='a.rs'\nidentifier='c'\nreplacement='d'\nscope={function='f'}");
        let src = "fn f(){\nlet a=0;\nlet c=1;\n}\n";
        std::fs::write(root.join("a.rs"), src).unwrap();
        let cut = cut::cut_with(
            api,
            r#"{"path":"a.rs","old_str":"let c=1;","new_str":"let d="#,
        );
        let (requests, signals) = run(root, api, task, vec![cut; 3]).await;
        assert!(
            user_text(&requests[1])
                .ends_with("Rename `c` to `d` in these lines, one line per edit:\n3: let c=1;"),
            "{api:?} {}",
            user_text(&requests[1])
        );
        assert!(!signals.iter().any(|s| s["type"] == "tool_call_started"));
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), src);
    }
}

#[tokio::test]
async fn retry_refusal_lists_lines_without_granting_a_read() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), SOURCE).unwrap();
        let replies = vec![
            done(api),
            edit(api, "early", "let a=0;", "let b=0;"),
            tool_reply(api, "r", "read_file", json!({"path":"a.rs"})),
            edit(
                api,
                "finish",
                "let a=0;\n    use_it(a);",
                "let b=0;\n    use_it(b);",
            ),
        ];
        let (requests, signals) = run(root, api, task, replies).await;
        assert!(user_text(&requests[2]).ends_with(&format!(
            "Read a.rs with read_file before editing.\n{SHORT}\n{BOTH}"
        )));
        assert!(signals.iter().any(|s| s["type"] == "tool_call_failed"));
        assert_eq!(signals.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn undeclared_file_keeps_its_edit_advice() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        std::fs::write(root.join("other.rs"), SOURCE).unwrap();
        let miss = tool_reply(
            api,
            "miss",
            "edit_file",
            json!({"path":"other.rs","old_str":"x","new_str":"x"}),
        );
        let (requests, _) = run(
            root,
            api,
            task,
            vec![
                miss,
                tool_reply(
                    api,
                    "exact",
                    "apply_patch",
                    json!({"path":"a.rs","content":EXACT}),
                ),
            ],
        )
        .await;
        assert!(result(&requests[1]).contains("old_str and new_str are identical"));
    }
}

#[tokio::test]
async fn exact_lines_share_the_available_notice_space() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        let first = format!("    let a=0; // {}", "z".repeat(114));
        std::fs::write(
            root.join("a.rs"),
            format!("fn f(){{\n{first}\nuse_it(a);\n}}\n"),
        )
        .unwrap();
        let (requests, _) = run(root, api, task, vec![cut::cut_edit(api); 3]).await;
        let expected = format!("{SHORT}\n2: {first}\n3: use_it(a);");
        assert!(
            user_text(&requests[1]).ends_with(&expected),
            "{}",
            user_text(&requests[1])
        );
    }
}
mod apart;
mod clearing;
mod had_end;
mod next_file;
mod proposal;
