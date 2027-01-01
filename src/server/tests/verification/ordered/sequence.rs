use super::*;

pub(super) fn compatible(root: &Path, ordered: bool) -> String {
    declared_rename(root);
    fs::write(root.join("a.rs"), START).unwrap();
    fs::write(root.join("other.rs"), "fn f(){let item=1;}\n").unwrap();
    let instruction = if ordered {
        "Follow the steps in order. Verify the changed lines with read_file before continuing.\n1. a.rs, change a to b in f\n2. other.rs, change item to value in f\n3. a.rs, change later to last in g"
    } else {
        "Change a to b and later to last in a.rs. Change item to value in other.rs."
    };
    let mut task = format!("[task]\nintent='edit'\nskill='rename'\ninstruction={instruction:?}\n");
    for (file, old, new, scope) in [
        ("a.rs", "a", "b", "f"),
        ("other.rs", "item", "value", "f"),
        ("a.rs", "later", "last", "g"),
    ] {
        task.push_str(&format!("[[task.bindings]]\nfile='{file}'\nidentifier='{old}'\nreplacement='{new}'\nscope={{function='{scope}'}}\n"));
    }
    task
}

async fn returning(api: ModelProtocol, ordered: bool) -> (String, usize, bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let task = compatible(root, ordered);
    // Each read precedes its own edit. The last read of a.rs is on a
    // different line and cannot verify the first change on lines 2 and 3.
    let replies = vec![
        read(api, "first", "a.rs", 1, 4),
        tool_reply(
            api,
            "one",
            "apply_patch",
            json!({"path":"a.rs","content":FIRST}),
        ),
        read(api, "second", "other.rs", 1, 1),
        change(api, "two", "other.rs", "item=1", "value=1"),
        read(api, "return", "a.rs", 5, 1),
        change(api, "three", "a.rs", "later=1", "last=1"),
    ];
    let (_, events) = through_finish(root, api, task, replies).await;
    let status = events.last().unwrap()["status"].as_str().unwrap();
    let approvals = events
        .iter()
        .filter(|s| s["type"] == "approval_request")
        .count();
    let validated = root.join("checks").exists();
    if status == "completed" {
        assert_eq!(
            fs::read_to_string(root.join("a.rs")).unwrap(),
            FIRST.replace("later", "last")
        );
        assert_eq!(
            fs::read_to_string(root.join("other.rs")).unwrap(),
            "fn f(){let value=1;}\n"
        );
    } else {
        assert!(
            events.iter().any(|s| s["code"] == "verification_failed"),
            "{events:?}"
        );
        assert_eq!(fs::read_to_string(root.join("a.rs")).unwrap(), FIRST);
        assert_eq!(
            fs::read_to_string(root.join("other.rs")).unwrap(),
            "fn f(){let item=1;}\n"
        );
    }
    (status.into(), approvals, validated)
}

#[tokio::test]
async fn returning_to_an_earlier_file_does_not_verify_the_preceding_edits() {
    let _guard = crate::test_support::ENV_LOCK.lock().await;
    let mut outcomes = Vec::new();
    for api in APIS {
        outcomes.push(returning(api, true).await);
    }
    assert_eq!(
        outcomes,
        vec![("failed".to_owned(), 1, false); 2],
        "task-edit/1/tx_3_0001: completed without ordered post-edit reads"
    );
}

#[tokio::test]
async fn unordered_multi_edit_needs_no_extra_reads() {
    let _guard = crate::test_support::ENV_LOCK.lock().await;
    for api in APIS {
        assert_eq!(returning(api, false).await, ("completed".into(), 3, true));
    }
}

#[tokio::test]
async fn a_gap_between_pages_keeps_the_next_edit_pending() {
    let _guard = crate::test_support::ENV_LOCK.lock().await;
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = compatible(root, true);
        let modified = START
            .replace("let a=0;", "let a=\"é\";\n    // λ")
            .replace('\n', "\r\n");
        fs::write(root.join("a.rs"), &modified).unwrap();
        let first = modified
            .replace("let a=", "let b=")
            .replace("use_it(a)", "use_it(b)");
        let next = |id| change(api, id, "other.rs", "item=1", "value=1");
        let replies = vec![
            tool_reply(
                api,
                "one",
                "apply_patch",
                json!({"path":"a.rs","content":first}),
            ),
            read(api, "top", "a.rs", 2, 1),
            read(api, "bottom", "a.rs", 4, 1),
            next("gap"),
            change(api, "absent", "a.rs", "text absent", "new text"),
            read(api, "middle", "a.rs", 3, 1),
            next("allowed"),
            read(api, "checked", "other.rs", 1, 1),
            change(api, "three", "a.rs", "later=1", "last=1"),
        ];
        let (_, events) = run(root, api, task, replies).await;
        let failures = events
            .iter()
            .filter(|s| s["type"] == "tool_call_failed")
            .map(|s| s["output"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            events.last().unwrap()["status"],
            "completed",
            "{failures:?}"
        );
        assert_eq!(failures.len(), 2, "{failures:?}");
        assert!(failures[0].contains("offset 3"), "{failures:?}");
        assert!(
            failures[1].contains("old_str was not found") && failures[1].contains("offset 3"),
            "{failures:?}"
        );
        assert_eq!(
            fs::read_to_string(root.join("a.rs")).unwrap(),
            first.replace("later", "last")
        );
    }
}
