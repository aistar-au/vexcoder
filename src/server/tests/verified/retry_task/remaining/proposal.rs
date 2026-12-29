use super::*;

#[tokio::test]
async fn declared_rename_checks_each_direct_write_before_approval() {
    for api in APIS {
        let unrelated = SOURCE.replace("a=0", "b=1");
        for (name, input) in [
            (
                "edit_file",
                json!({"path":"a.rs","old_str":"a=0","new_str":"b=1"}),
            ),
            ("write_file", json!({"path":"a.rs","content":unrelated})),
            ("apply_patch", json!({"path":"a.rs","content":unrelated})),
            (
                "apply_patch",
                json!({"path":"a.rs","patch":"@@ -2,1 +2,1 @@\n-    let a=0;\n+    let b=1;\n"}),
            ),
            (
                "rename_file",
                json!({"old_path":"a.rs","new_path":"moved.rs"}),
            ),
            (
                "rename_file",
                json!({"old_path":"incoming.rs","new_path":"a.rs"}),
            ),
        ] {
            let space = tempfile::tempdir().unwrap();
            let root = space.path();
            let task = declared_rename(root);
            std::fs::write(root.join("a.rs"), SOURCE).unwrap();
            let exact = SOURCE.replace("a=0", "b=0").replace("(a)", "(b)");
            std::fs::write(root.join("incoming.rs"), &exact).unwrap();
            let mut config = Config::default_for_tui();
            config.working_dir = root.into();
            let rejected = tool_reply(api, "bad", name, input.clone());
            let (requests, events) = scripted(
                config,
                api,
                task,
                vec![rejected, done(api), done(api), done(api)],
            )
            .await;
            assert!(
                !events
                    .iter()
                    .any(|e| e["type"] == "approval_request" && e["tool_name"] == name),
                "{api:?} {name} {input}"
            );
            let refused = events
                .iter()
                .find(|e| e["type"] == "tool_call_failed")
                .unwrap();
            let text = refused["output"].as_str().unwrap();
            assert!(
                text.len() <= 300
                    && text.contains(if name == "rename_file" {
                        "declared file"
                    } else {
                        "Change only a to b."
                    }),
                "{name} {input} {text}"
            );
            if name != "edit_file" {
                assert!(result(&requests[1]).contains(text));
            }
            assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), SOURCE);
            assert_eq!(
                std::fs::read_to_string(root.join("incoming.rs")).unwrap(),
                exact
            );
            assert!(!root.join("moved.rs").exists());
            assert!(!root.join("checks").exists());
        }
    }
}

#[tokio::test]
async fn declared_rename_keeps_partial_progress_and_refuses_a_reversal() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), SOURCE).unwrap();
        let (requests, events) = run(
            root,
            api,
            task,
            vec![
                edit(api, "first", "a=0", "b=0"),
                edit(api, "undo", "b=0", "a=0"),
                edit(api, "last", "(a)", "(b)"),
            ],
        )
        .await;
        assert!(result(&requests[2]).contains("3:     use_it(a);"));
        assert_eq!(
            events
                .iter()
                .filter(|e| e["type"] == "approval_request" && e["tool_name"] == "edit_file")
                .count(),
            2
        );
        assert_eq!(events.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn declared_rename_refuses_last_in_head_with_instead_of_next() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root)
            .replace("Rename a to b", "Rename last to final_line")
            .replace("identifier='a'", "identifier='last'")
            .replace("replacement='b'", "replacement='final_line'")
            .replace("function='f'", "function='next'");
        let source = crate::server::tests::repairs::fixtures().await.pages_source;
        std::fs::write(root.join("a.rs"), &source).unwrap();
        let old = source
            .lines()
            .skip(327)
            .take(2)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(old.starts_with("        let last = "));
        let bad = edit(
            api,
            "wrong",
            &old,
            &old.replace("let last =", "let final_line ="),
        );
        let (requests, events) =
            run(root, api, task, vec![bad, done(api), done(api), done(api)]).await;
        assert!(std::fs::read_to_string(root.join("a.rs")).unwrap() == source);
        let text = user_text(&requests[1]);
        assert!(
            text.contains("Line 328 is outside the requested function."),
            "{text}"
        );
        assert!(text.contains("304:") && text.contains("308:"));
        assert!(
            !events
                .iter()
                .any(|e| e["type"] == "approval_request" && e["tool_name"] == "edit_file")
        );
    }
}

#[tokio::test]
async fn declared_rename_can_repair_one_extra_change_at_a_time() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), SOURCE).unwrap();
        std::fs::write(
            root.join("earlier"),
            SOURCE
                .replace("a=0", "b=0")
                .replace("    use_it", "    extra();\n    more();\n    use_it"),
        )
        .unwrap();
        let earlier = tool_reply(
            api,
            "prior",
            "run_command",
            json!({"command":"sh","args":["-c","cat earlier > a.rs"]}),
        );
        let mut config = Config::default_for_tui();
        config.working_dir = root.into();
        let (_, events) = scripted(
            config,
            api,
            task,
            vec![
                earlier,
                edit(api, "swap", "    extra();\n", "    different();\n"),
                edit(api, "one", "    extra();\n", ""),
                edit(api, "two", "    more();\n", ""),
                edit(api, "last", "(a)", "(b)"),
            ],
        )
        .await;
        assert_eq!(
            events
                .iter()
                .filter(|e| e["type"] == "tool_call_failed")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e["type"] == "approval_request" && e["tool_name"] == "edit_file")
                .count(),
            3
        );
        assert_eq!(events.last().unwrap()["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            SOURCE.replace("a=0", "b=0").replace("(a)", "(b)")
        );
    }
}
