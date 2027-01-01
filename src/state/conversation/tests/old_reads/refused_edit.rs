use super::*;

/// Issue 510: a long refused patch filled the window, and the cut cleared the reads that it was
/// copied from. The model then sent the same patch again, without the file in sight.
#[test]
fn a_refused_edit_keeps_the_reads_of_its_file() {
    refused_edit_keeps_reads(false);
}

/// A check notice is a lone user message, so the exchanges after it are not in step with pairs.
#[test]
fn a_notice_between_the_reads_leaves_them_kept() {
    refused_edit_keeps_reads(true);
}

fn refused_edit_keeps_reads(notice: bool) {
    let body: String = (1..=80)
        .map(|n| format!("let value_{n} = {n};\n"))
        .collect();
    let mut reader = Reader::new("edited.rs", &body);
    fs::write(reader.dir.path().join("other.rs"), &body).unwrap();
    reader.ask(1);
    let first = reader.read(1, 30);
    reader.answered();
    if notice {
        reader
            .manager
            .push_user_message("The check still fails.".into(), None);
    }
    let second = reader.read(31, 30);
    reader.answered();
    reader.path = "other.rs".into();
    let unrelated = reader.read(1, 30);
    reader.answered();

    let patch = " let value_1 = 1;\n".repeat(20);
    let call = ContentBlock::ToolUse {
        id: "refused".into(),
        name: "apply_patch".into(),
        input: json!({ "path": "edited.rs", "patch": patch }),
        metadata: None,
    };
    let result = ContentBlock::ToolResult {
        tool_use_id: "refused".into(),
        content: "apply_patch did not run: The patch changes nothing.".into(),
        is_error: true,
    };
    for (role, block) in [("assistant", call), ("user", result)] {
        reader.manager.api_messages.push(ApiMessage {
            role: role.into(),
            content: Content::Blocks(vec![block]),
            cache_hint: None,
        });
    }

    cut(&mut reader.manager);
    let sent = serde_json::to_string(&reader.manager.api_messages).unwrap();
    for id in [&first, &second] {
        let seen = reader.seen(id);
        assert_ne!(seen, CLEARED, "{sent}");
        assert!(seen.contains("let value_"), "{seen}");
    }
    assert!(
        !sent.contains(&unrelated) || reader.seen(&unrelated) == CLEARED,
        "{sent}"
    );
}

/// Live run on 772c1f76: after four refused patches the file's reads were gone. The read was counted
/// as kept and again as part of the suffix, and the last step removed whole exchanges without it.
#[test]
fn a_protected_read_survives_removal_of_whole_exchanges() {
    let body: String = (1..=80)
        .map(|n| format!("let value_{n} = {n};\n"))
        .collect();
    let mut reader = Reader::new("edited.rs", &body);
    reader.ask(1);
    let refused = |reader: &mut Reader, id: &str| {
        let call = ContentBlock::ToolUse {
            id: id.into(),
            name: "apply_patch".into(),
            input: json!({ "path": "edited.rs", "patch": " let value_1 = 1;\n".repeat(20) }),
            metadata: None,
        };
        let result = ContentBlock::ToolResult {
            tool_use_id: id.into(),
            content: "apply_patch did not run: The patch changes nothing.".into(),
            is_error: true,
        };
        for (role, block) in [("assistant", call), ("user", result)] {
            reader.manager.api_messages.push(ApiMessage {
                role: role.into(),
                content: Content::Blocks(vec![block]),
                cache_hint: None,
            });
        }
    };
    refused(&mut reader, "first");
    let read = reader.read(1, 30);
    reader.answered();
    refused(&mut reader, "second");

    cut(&mut reader.manager);
    let sent = serde_json::to_string(&reader.manager.api_messages).unwrap();
    assert!(
        !sent.contains("\"id\":\"first\""),
        "nothing was removed: {sent}"
    );
    assert!(sent.contains(&read), "the read was removed: {sent}");
    assert!(reader.seen(&read).contains("let value_"), "{sent}");
}
