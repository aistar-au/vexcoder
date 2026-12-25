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
    cut(&mut reader.manager);
    assert_eq!(reader.seen(&old), CLEARED);
    assert_eq!(reader.manager.text_of_read(&old), None, "the text is held");
    reader.answered();
    reader.refuses("same();");
    // The model may still mean the first place, so the second alone is no answer.
    reader.read(62, 1);
    reader.answered();
    reader.refuses("same();");
    // One place in the whole file needs no read.
    assert_eq!(reader.edit("only();").unwrap(), 63);
    assert_eq!(reader.text(), twins().replace("only();", "changed();"));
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
    assert!(before.len() == 10 && before.contains_key(&notes));
    reader.manager.rewrites_before_sending();
    cut(&mut reader.manager);
    assert_eq!(reader.seen(&old), CLEARED);
    let rewrites = reader.manager.rewrites_before_sending();
    let causes: Vec<_> = rewrites.iter().map(|one| one.cause).collect();
    assert_eq!(causes, [RewriteCause::BudgetPrune]);
    assert_eq!(files(&root), before);
}
