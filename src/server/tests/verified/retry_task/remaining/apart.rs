use super::*;

const GAP: &str = "fn f(){\n    let a=0;\n    keep();\n    use_it(a);\n}\n";
const OLD: &str = "    let a=0;\n    use_it(a);";
const NEW: &str = "    let b=0;\n    use_it(b);";

fn read(api: ModelProtocol) -> String {
    tool_reply(api, "seen", "read_file", json!({"path":"a.rs"}))
}

#[tokio::test]
async fn separated_rename_shows_the_actual_change_before_approval() {
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), GAP).unwrap();
        let (requests, events) = run(
            root,
            api,
            task,
            vec![read(api), edit(api, "apart", OLD, NEW)],
        )
        .await;
        assert_eq!(requests.len(), 2);
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            GAP.replace("let a", "let b").replace("(a)", "(b)")
        );
        let at = events
            .iter()
            .position(|s| s["type"] == "approval_request" && s["tool_name"] == "edit_file")
            .unwrap();
        let preview = events[..at]
            .iter()
            .filter_map(|s| s["line"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for line in [
            "2 -     let a=0;",
            "2 +     let b=0;",
            "3       keep();",
            "4 -     use_it(a);",
            "4 +     use_it(b);",
        ] {
            assert!(preview.contains(line), "{api:?} {preview}");
        }
        assert_eq!(events.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn separated_rename_refuses_ambiguous_or_unrelated_lines() {
    for api in APIS {
        for (source, old, new) in [
            (
                GAP,
                "    use_it(a);\n    let a=0;",
                "    use_it(b);\n    let b=0;",
            ),
            (
                "fn f(){\n    let a=0;\n    keep();\n    use_it(a);\n    use_it(a);\n}\n",
                OLD,
                NEW,
            ),
            (GAP, OLD, "    let b=1;\n    use_it(b);"),
            (GAP, OLD, "    let b=0;"),
            (
                "fn f(){\n    let a=0;\n}\nfn g(){\n    use_it(a);\n}\n",
                OLD,
                NEW,
            ),
        ] {
            let space = tempfile::tempdir().unwrap();
            let root = space.path();
            let task = declared_rename(root);
            std::fs::write(root.join("a.rs"), source).unwrap();
            let (requests, events) = run(
                root,
                api,
                task,
                vec![
                    read(api),
                    edit(api, "apart", old, new),
                    done(api),
                    done(api),
                    done(api),
                ],
            )
            .await;
            assert!(result(&requests[2]).contains(SHORT));
            assert!(events.iter().any(|s| s["type"] == "tool_call_failed"));
            assert_ne!(events.last().unwrap()["status"], "completed");
            assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), source);
        }
    }
}

#[tokio::test]
async fn separated_rename_needs_every_line_read_and_preserves_line_endings() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        let text = GAP.replace('\n', "\r\n");
        std::fs::write(root.join("a.rs"), &text).unwrap();
        let (requests, events) = run(
            root,
            api,
            task,
            vec![
                tool_reply(api, "some", "read_file", json!({"path":"a.rs","limit":2})),
                edit(api, "early", OLD, NEW),
                read(api),
                edit(api, "later", OLD, NEW),
            ],
        )
        .await;
        assert!(
            result(&requests[2])
                .contains("Read a.rs with read_file before editing.\nLines 2 and 4 are apart.")
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| s["type"] == "tool_call_failed")
                .count(),
            1
        );
        assert_eq!(events.last().unwrap()["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            text.replace("let a", "let b").replace("(a)", "(b)")
        );
    }
}

#[tokio::test]
async fn refusal_keeps_the_reason_and_both_names_when_lines_are_long() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        let prefix = format!("    /*{}*/ ", "é".repeat(240));
        let old = format!("{prefix}let a=0;\n{prefix}use_it(a);");
        let new = old.replace("let a", "let b").replace("(a)", "(b)");
        let source = format!("fn f(){{\n{}\n}}\n", old.replace('\n', "\n    keep();\n"));
        std::fs::write(root.join("a.rs"), &source).unwrap();
        let (requests, events) = run(
            root,
            api,
            task,
            vec![
                edit(api, "early", &old, &new),
                done(api),
                done(api),
                done(api),
            ],
        )
        .await;
        let refusal = events
            .iter()
            .find(|s| s["type"] == "tool_call_failed")
            .unwrap()["output"]
            .as_str()
            .unwrap();
        assert!(refusal.chars().count() <= 300);
        assert!(refusal.starts_with(&format!(
            "Read a.rs with read_file before editing.\nLines 2 and 4 are apart.\n{SHORT}"
        )));
        assert!(refusal.ends_with("\n2\n4"), "{refusal}");
        assert!(user_text(&requests[1]).ends_with(refusal));
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), source);
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn declared_rename_uses_one_workspace_key_for_refusal_notice_and_split_edit() {
    for api in APIS {
        let mut results = Vec::new();
        for path in ["src/a.rs", "./src/a.rs"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let task = declared_rename(root).replace("a.rs", "src/a.rs");
            std::fs::create_dir(root.join("src")).unwrap();
            std::fs::write(root.join("src/a.rs"), GAP).unwrap();
            let split = |id| {
                tool_reply(
                    api,
                    id,
                    "edit_file",
                    json!({"path": path, "old_str": OLD, "new_str": NEW}),
                )
            };
            let read = tool_reply(api, "read", "read_file", json!({"path":"src/a.rs"}));
            let (requests, events) =
                run(root, api, task, vec![split("early"), read, split("ready")]).await;
            let failed: Vec<_> = events
                .iter()
                .filter(|s| s["type"] == "tool_call_failed")
                .collect();
            assert_eq!(failed.len(), 1, "{api:?} {path}: {failed:?}");
            let reason = failed[0]["output"].as_str().unwrap();
            let expected = format!(
                "Read src/a.rs with read_file before editing.\nLines 2 and 4 are apart.\n{SHORT}\n2:     let a=0;\n4:     use_it(a);"
            );
            assert_eq!(reason, expected, "{api:?} {path}");
            assert!(user_text(&requests[1]).ends_with(&expected));
            assert_eq!(requests.len(), 3);
            assert_eq!(
                events
                    .iter()
                    .filter(|s| s["type"] == "approval_request" && s["tool_name"] == "edit_file")
                    .count(),
                1
            );
            assert_eq!(events.last().unwrap()["status"], "completed");
            let bytes = std::fs::read(root.join("src/a.rs")).unwrap();
            assert_eq!(
                bytes,
                GAP.replace("let a", "let b")
                    .replace("(a)", "(b)")
                    .as_bytes()
            );
            results.push((reason.to_owned(), bytes));
        }
        assert_eq!(results[0], results[1]);
    }
}
