//! After the result of an old read was cleared in place (issue 502).
use super::reading::*;
use super::*;
use crate::api::client::ServerInfo;
use crate::session_notes::resolve_notes_path_for_write;
use crate::state::conversation::old_reads::CLEARED;
use crate::state::conversation::prompt_log::RewriteCause;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn twins() -> String {
    let filler = "let filler = 0;\n".repeat(60);
    format!("same();\n{filler}same();\nonly();\n")
}

/// A pulse that has read the first of two equal lines, and then a part without them.
fn read_twice() -> (Reader, String) {
    let mut reader = Reader::new("a.rs", &twins());
    reader.ask(1);
    let old = reader.read(1, 40);
    reader.answered();
    reader.read(45, 5);
    (reader, old)
}

/// The next request has to be shorter than this one.
fn cut(manager: &mut ConversationManager) {
    let now = manager.client.fixed_prompt_tokens() + manager.counted_history();
    manager.refused_prompt = Some(now);
    assert!(manager.admit_request(0, 0).unwrap().cut.is_some());
}

impl ConversationManager {
    /// For the tests of the app: a conversation whose old read was just cleared in place.
    pub(crate) fn test_with_cleared_read() -> (Self, TempDir) {
        let (mut reader, old) = read_twice();
        cut(&mut reader.manager);
        assert_eq!(reader.seen(&old), CLEARED);
        (reader.manager, reader.dir)
    }
}

#[test]
fn cleared_read_can_be_repeated_once_and_stays_bounded() {
    let mut manager = manager_in_pulse();
    manager.client.set_server_info(ServerInfo {
        n_ctx: 8_192,
        ..ServerInfo::default()
    });
    let text = "let value = 1;\n".repeat(80);
    let read = |manager: &mut ConversationManager, id: &str, path: &str| {
        round(manager, id, "read_file", path, &text);
        let call = ContentBlock::ToolUse {
            id: id.into(),
            name: "read_file".into(),
            input: json!({ "value": path }),
            metadata: None,
        };
        let result = ContentBlock::ToolResult {
            tool_use_id: id.into(),
            content: text.clone(),
            is_error: false,
        };
        for (role, block) in [("assistant", call), ("user", result)] {
            manager.api_messages.push(ApiMessage {
                role: role.into(),
                content: Content::Blocks(vec![block]),
                cache_hint: None,
            });
        }
        manager.round_made_progress()
    };
    manager.api_messages = vec![ApiMessage {
        role: "user".into(),
        content: Content::Text("question".into()),
        cache_hint: None,
    }];
    assert!(read(&mut manager, "1", "a"));
    assert!(read(&mut manager, "2", "b"));
    // An admission that changes nothing makes no repeat free.
    assert!(manager.admit_request(0, 0).unwrap().cut.is_none());
    assert!(!read(&mut manager, "3", "a"));
    cut(&mut manager);
    let sent = serde_json::to_string(&manager.api_messages).unwrap();
    assert!(sent.contains(CLEARED), "{sent}");
    assert!(read(&mut manager, "4", "a"), "the text was gone");
    assert!(!read(&mut manager, "5", "a"), "now it is there");
}

#[test]
fn cleared_read_revokes_ambiguous_edit_and_keeps_gone() {
    let (reader, _) = read_twice();
    assert_eq!(reader.edit("same();").unwrap(), 1, "it was shown whole");

    let (mut reader, old) = read_twice();
    let before = super::edit_location_probe::reads(&reader);
    assert_eq!(before[0].lines, (1, 40));
    assert_eq!(before[0].shown, Some(0..632));
    cut(&mut reader.manager);
    assert_eq!(reader.seen(&old), CLEARED);
    assert_eq!(reader.manager.text_of_read(&old), None, "the text is held");
    reader.answered();
    let after = super::edit_location_probe::reads(&reader);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].lines, before[0].lines);
    assert_eq!(after[0].shown, None);
    assert_eq!(after[1].lines, (45, 49));
    assert_eq!(after[1].shown, Some(696..776));
    reader.refuses("same();");
    // The model may still mean the first place, so the second alone is no answer.
    reader.read(62, 1);
    reader.answered();
    reader.refuses("same();");
    // One place in the whole file needs no read.
    assert_eq!(reader.edit("only();").unwrap(), 63);
    assert_eq!(reader.text(), twins().replace("only();", "changed();"));
}

/// Authority comes from accepted bytes of this version, even after a partial read.
#[test]
fn carriage_and_range_authority_stops_at_the_last_delivered_byte() {
    for line in ["needle\r\n", "é\n"] {
        let text = format!("a\n{line}{line}end");
        let mut reader = Reader::new("a.rs", &text);
        let id = reader.read(2, 1);
        assert_eq!(payload(&reader.seen(&id)).as_bytes(), line.as_bytes());
        assert_eq!(super::edit_location_probe::reads(&reader)[0].shown, None);
        reader.answered();
        let accepted = super::edit_location_probe::reads(&reader);
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].lines, (2, 2));
        assert_eq!(accepted[0].shown, Some(2..2 + line.len() as u64));
        assert_eq!(reader.text(), text);
    }
}

#[test]
fn a_replaced_file_at_a_cursor_boundary_grants_no_read() {
    let mut reader = Reader::new("a.rs", &"x".repeat(10_000));
    let id = reader.read(1, 1);
    let shown = reader.seen(&id);
    let end = payload(&shown).len();
    let cursor = next_cursor(&shown).unwrap();
    reader.answered();
    assert_eq!(
        super::edit_location_probe::reads(&reader)[0].shown,
        Some(0..end as u64)
    );
    let changed = format!("{}é{}", "x".repeat(end - 1), "x".repeat(9_999 - end));
    fs::write(reader.dir.path().join(&reader.path), &changed).unwrap();
    let err = reader.call(json!({"cursor":cursor})).unwrap_err();
    assert!(err.to_string().contains("file_changed"), "{err}");
    reader.answered();
    assert!(super::edit_location_probe::reads(&reader).is_empty());
    assert_eq!(reader.text(), changed);
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![root.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => open.push(path),
                false => drop(found.insert(path.clone(), fs::read(path).unwrap())),
            }
        }
    }
    found
}

#[test]
fn clearing_leaves_persistent_stores_unchanged() {
    let (mut reader, old) = read_twice();
    let root = reader.dir.path().to_path_buf();
    for (path, text) in [
        (".vex/config.toml", "model_name = \"local/default\"\n"),
        (".vex/AGENTS.md", "Rules.\n"),
        (".vex/PROJECT.md", "Project.\n"),
        (".vex/state/one.json", "{}"),
        (".vex/state/one.working-set.json", "{}"),
        (".vex/state/one.join.json", "{}"),
        (".vex/state/one.channel.jsonl", "{}\n"),
        ("AGENTS.md", "Rules.\n"),
        ("notes/memory.md", "- a note\n"),
        ("notes/memory.candidates.json", "[]"),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let notes = root.join("notes/memory.md");
    let notes = resolve_notes_path_for_write(Some(&notes)).unwrap();
    let before = files(&root);
    assert!(before.len() == 11 && before.contains_key(&notes));
    reader.manager.rewrites_before_sending();
    cut(&mut reader.manager);
    assert_eq!(reader.seen(&old), CLEARED);
    let rewrites = reader.manager.rewrites_before_sending();
    let causes: Vec<_> = rewrites.iter().map(|one| one.cause).collect();
    assert_eq!(causes, [RewriteCause::BudgetPrune]);
    assert_eq!(files(&root), before);
}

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
