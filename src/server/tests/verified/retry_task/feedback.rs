use super::*;

// Saved accepted edits with a passing check before the task ended:
// Debian f2b62b6f task-edit/1/tx_26_0001, Windows 4ccc8401 task-edit/1/tx_3_0001,
// Duet 02e25379 task-edit/1/tx_28_0001.
async fn check_named_feedback(protocol: ModelProtocol, fail_first: bool) {
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    declared_rename(root);
    std::fs::write(root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='focused'\nprogram='sh'\nargs=['-c','echo checked >> checks; grep -q fixed a.rs || { echo error: expected fixed; exit 7; }']\n").unwrap();
    let input = "[task]\nintent='edit'\ninstruction='Repair the function in a.rs.'".into();
    let write = |id, text| {
        tool_reply(
            protocol,
            id,
            "apply_patch",
            json!({"path":"a.rs","content":text}),
        )
    };
    let mut replies = vec![];
    if fail_first {
        replies.push(write("first", "fn partial() {}\n"));
    }
    replies.push(write("last", "fn fixed() {}\n"));
    replies.push(done(protocol));
    let (requests, events) = run(root, protocol, input, replies).await;
    let last = 1 + usize::from(fail_first);
    assert_eq!(requests.len(), last + 1, "{events:?}");
    if fail_first {
        assert!(requests[1].to_string().contains("error: expected fixed"));
    }
    assert!(
        requests[last]
            .to_string()
            .contains("Validation passed. Exit 0.")
    );
    assert_eq!(events.last().unwrap()["status"], "completed");
    assert_eq!(
        std::fs::read_to_string(root.join("checks"))
            .unwrap()
            .lines()
            .count(),
        last
    );
    assert!(!events.iter().any(|e| {
        e["line"]
            .as_str()
            .is_some_and(|s| s.starts_with("Edit attempt 2"))
    }));
}

#[tokio::test]
async fn named_check_after_edit_messages() {
    for fail in [false, true] {
        check_named_feedback(ModelProtocol::MessagesV1, fail).await;
    }
}

#[tokio::test]
async fn named_check_after_edit_chat() {
    for fail in [false, true] {
        check_named_feedback(ModelProtocol::ChatCompat, fail).await;
    }
}

#[tokio::test]
async fn six_renames_keep_native_feedback_until_all_bindings_match() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let (input, _) = six(root);
        let mut replies = vec![tool_reply(
            protocol,
            "first",
            "apply_patch",
            json!({"path":"a.rs","content":"fn f(){let b=0;use_it(b);}\n"}),
        )];
        replies.extend(vec![done(protocol); 3]);
        let (requests, _) = run(root, protocol, input, replies).await;
        assert!(requests.len() > 1);
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(b);}\n"
        );
        assert!(
            !requests
                .iter()
                .any(|r| r.to_string().contains("Validation passed."))
        );
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn failed_named_check_counts_only_when_the_model_stops() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        declared_rename(root);
        std::fs::write(root.join(".vex/validate.toml"),
            "[[commands]]\nlabel='focused'\nprogram='sh'\nargs=['-c','echo checked >> checks; echo error: missing change; exit 1']\n").unwrap();
        let task = "[task]\nintent='edit'\ninstruction='Repair a.rs.'".into();
        let mut replies = vec![tool_reply(
            protocol,
            "change",
            "apply_patch",
            json!({"path":"a.rs","content":"fn partial() {}\n"}),
        )];
        replies.extend(vec![done(protocol); 3]);
        let (requests, signals) = run(root, protocol, task, replies).await;
        assert_eq!(requests.len(), 4);
        assert!(requests[1].to_string().contains("error: missing change"));
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert_eq!(
            std::fs::read_to_string(root.join("checks"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
}

// #510, b48f13c8, task-edit/1/tx_4_0001 and task-edit/1/tx_5_0001.
// src/tools/pages.rs, no rename.
// A panic printed actual output without the condition that rejected it.
async fn check_assertion_before_edit(protocol: ModelProtocol) {
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    declared_rename(root);
    std::fs::write(root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='focused'\nprogram='cargo'\nargs=['test','--lib','tests::short_read','--','--exact']\n").unwrap();
    std::fs::write(root.join("reader_tests.rs"),
        "#[test]\nfn short_read() {\n    let page = read(2, 1);\n    assert!(\n        page.contains(\"pear\") && !page.contains(\"plum\"),\n        \"{page}\"\n    );\n}\n// unrelated source\n").unwrap();
    let words = "The Rust test tests::short_read fails:\nthread 'tests::short_read' (7) panicked at reader_tests.rs:3:5:\npear\nplum\nRepair the reader in a.rs.";
    let task = format!("[task]\nintent='edit'\ninstruction={}", json!(words));
    let replies = vec![
        tool_reply(protocol, "first", "read_file", json!({"path":"a.rs"})),
        tool_reply(
            protocol,
            "second",
            "read_file",
            json!({"path":"a.rs","limit":1}),
        ),
        done(protocol),
        done(protocol),
        done(protocol),
    ];
    let (requests, _) = run(root, protocol, task, replies).await;
    assert!(requests.len() >= 3);
    assert!(!requests[0].to_string().contains("!page.contains"));
    for request in &requests[1..3] {
        let wire = request["messages"].to_string();
        assert!(wire.contains("!page.contains"), "missing failing assertion");
        assert_eq!(wire.matches("!page.contains").count(), 1);
        assert!(wire.contains("read(2, 1)"));
        assert!(wire.contains("reader_tests.rs:4."));
        assert!(!wire.contains("unrelated source"));
        assert_eq!(request["tools"], requests[0]["tools"]);
    }
    assert_eq!(
        requests[0]["messages"].as_array().unwrap().last().unwrap()["content"],
        words
    );
}

#[tokio::test]
async fn first_edit_has_failing_assertion_messages() {
    check_assertion_before_edit(ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn first_edit_has_failing_assertion_chat() {
    check_assertion_before_edit(ModelProtocol::ChatCompat).await;
}

// #510, 79b7505a, task-edit/1/tx_3_0001, src/tools/pages.rs, no rename.
// Both arms were visible, but the constructor choosing one of them was missing.
async fn check_selector(protocol: ModelProtocol) {
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    declared_rename(root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join(".vex/validate.toml"),
            "[[commands]]\nlabel='focused'\nprogram='cargo'\nargs=['test','--lib','tests::short_read','--','--exact']\n").unwrap();
    std::fs::write(root.join("reader_tests.rs"),
            "#[test]\nfn short_read() {\n    let page = op.select_rows(2, 1).unwrap();\n    assert!(page.contains(\"pear\"));\n}\n").unwrap();
    std::fs::write(root.join("src/select.rs"),
            "impl Reader {\n fn select_rows(&self, from: usize, n: usize) -> Result<String> {\n   let src = Mode::Rows { from, n };\n   self.render(src)\n }\n fn unrelated(&self) { private_helper(Mode::Rows); }\n}").unwrap();
    std::fs::write(root.join("src/render.rs"),
            "impl Reader {\n fn render(&self, src: Mode) -> Result<String> {\n   let stop = self.upper(src);\n   Ok(format!(\"{stop}\"))\n }\n fn upper(&self, src: Mode) -> usize {\n  match src { Mode::Rows { from, n } => from+n, Mode::Bytes(end) => end }\n }\n}").unwrap();
    let words = "thread 'tests::short_read' (1) panicked at reader_tests.rs:4:5:\nplum\nThe fault is in `fn upper` in src/render.rs, which begins at line 6. Repair it.";
    let task = format!("[task]\nintent='edit'\ninstruction={}", json!(words));
    let replies = vec![
        tool_reply(
            protocol,
            "first",
            "read_file",
            json!({"path":"src/render.rs","offset":6,"limit":4}),
        ),
        tool_reply(
            protocol,
            "unread",
            "edit_file",
            json!({"path":"src/select.rs","old_str":"Mode::Rows","new_str":"Mode::Bytes"}),
        ),
        done(protocol),
        done(protocol),
        done(protocol),
    ];
    let (requests, _) = run(root, protocol, task, replies).await;
    let next = requests[1]["messages"].to_string();
    assert!(next.contains("page.contains"));
    assert!(
        next.contains("let src = Mode::Rows { from, n };"),
        "missing selector on {protocol:?}"
    );
    assert!(next.contains("self.render(src)"));
    assert!(next.contains("self.upper(src)"));
    assert!(!next.contains("private_helper"));
    assert_eq!(requests[0]["tools"], requests[1]["tools"]);
    // A unique snippet can already be edited without a prior read.
    // An excerpt must not resolve two identical snippets.
    let refusal = requests[2]["messages"].to_string();
    assert!(
        refusal.contains("old_str appears 2 times in src/select.rs"),
        "{refusal}"
    );
    assert!(
        std::fs::read_to_string(root.join("src/select.rs"))
            .unwrap()
            .matches("Mode::Rows")
            .count()
            == 2
    );
}
#[tokio::test]
async fn named_test_links_the_selector_messages() {
    check_selector(ModelProtocol::MessagesV1).await;
}
#[tokio::test]
async fn named_test_links_the_selector_chat() {
    check_selector(ModelProtocol::ChatCompat).await;
}

// Linux CPU run on b48f13c8, task-edit/1/tx_12_0001 and task-edit/1/tx_14_0001.
// A successful restoration must be visible before another edit.
async fn check_restoration(protocol: ModelProtocol) {
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    declared_rename(root);
    let original = std::fs::read_to_string(root.join("a.rs")).unwrap();
    std::fs::write(root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='focused'\nprogram='sh'\nargs=['-c','echo checked >> checks; grep -q fixed a.rs || { echo error: expected fixed; exit 7; }']\n").unwrap();
    let write = |id, text: &str| {
        tool_reply(
            protocol,
            id,
            "apply_patch",
            json!({"path":"a.rs","content":text}),
        )
    };
    let replies = vec![
        write("attempt", "fn partial() {}\n"),
        write("restore", &original),
        write("repair", "fn fixed() {}\n"),
        done(protocol),
    ];
    let input = "[task]\nintent='edit'\ninstruction='Repair the function in a.rs.'".into();
    let (requests, events) = run(root, protocol, input, replies).await;
    assert_eq!(requests.len(), 4);
    let last = |i: usize| {
        requests[i]["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap_or("")
    };
    assert!(last(1).contains("error: expected fixed"));
    assert!(last(2).contains("restored the starting") && last(2).contains("No changes remain"));
    assert!(last(3).contains("Validation passed. Exit 0."));
    assert_eq!(events.last().unwrap()["status"], "completed");
    assert_eq!(
        std::fs::read_to_string(root.join("checks"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn fixed() {}\n"
    );
}

#[tokio::test]
async fn undo_feedback_messages() {
    check_restoration(ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn undo_feedback_chat() {
    check_restoration(ModelProtocol::ChatCompat).await;
}

// #510, Windows 5d70fde3, task-edit/1/tx_5_0001, src/tools/pages.rs, no rename.
// An edit moved the failure to another assertion of the same test, and the
// request still quoted only the first one.
async fn check_moved_assertion(protocol: ModelProtocol) {
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    declared_rename(root);
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='moved-assertion'\nversion='0.1.0'\nedition='2021'\n[lib]\npath='a.rs'\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='focused'\nprogram='cargo'\nargs=['test','--offline','--target-dir','built','--lib','tests::short_read','--','--exact']\n").unwrap();
    let source = |sum: &str| {
        format!(
            "pub fn last(first: usize, ends: usize) -> usize {{\n    {sum}\n}}\n#[cfg(test)]\n#[path = \"reader_tests.rs\"]\nmod tests;\n"
        )
    };
    std::fs::write(root.join("a.rs"), source("first + ends")).unwrap();
    std::fs::write(root.join("reader_tests.rs"),
        "use super::*;\n#[test]\nfn short_read() {\n    let open = last(2, 0);\n    assert!(open == 2, \"got {open}\");\n    let closed = last(2, 2);\n    assert!(closed == 3, \"got {closed}\");\n}\n// unrelated source\n").unwrap();
    let words = "The Rust test tests::short_read fails:\nthread 'tests::short_read' (7) panicked at reader_tests.rs:7:5:\ngot 4\nRepair the sum in a.rs.";
    let task = format!("[task]\nintent='edit'\ninstruction={}", json!(words));
    let change = |id, old: &str, new: &str| {
        tool_reply(
            protocol,
            id,
            "edit_file",
            json!({"path":"a.rs","old_str":old,"new_str":new}),
        )
    };
    let replies = vec![
        tool_reply(protocol, "read", "read_file", json!({"path":"a.rs"})),
        change("first", "    first + ends\n", "    first + ends - 1\n"),
        change("second", "ends - 1\n", "ends - usize::from(true)\n"),
        done(protocol),
        done(protocol),
        done(protocol),
    ];
    let (requests, _) = run(root, protocol, task, replies).await;
    let wire = |i: usize| requests[i]["messages"].to_string();
    assert!(wire(1).contains("closed == 3"));
    assert!(!wire(1).contains("open == 2"));
    let moved = wire(2);
    assert!(moved.contains("reader_tests.rs:5"), "{moved}");
    assert!(moved.contains("open == 2"), "missing the new assertion");
    assert!(moved.contains("last(2, 0)"));
    assert!(!moved.contains("unrelated source"));
    // The same line failed again, so its source is not repeated.
    assert_eq!(wire(3).matches("open == 2").count(), 1);
    assert_eq!(requests[0]["tools"], requests[3]["tools"]);
}

#[tokio::test]
async fn moved_assertion_reaches_the_next_request_messages() {
    check_moved_assertion(ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn moved_assertion_reaches_the_next_request_chat() {
    check_moved_assertion(ModelProtocol::ChatCompat).await;
}
