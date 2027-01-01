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

mod evidence;
