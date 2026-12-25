//! Edits and searches in files that are larger than the window. The model sees only parts of such a
//! file, so each test takes the old text from what `read_file` showed, as a model does.
use super::reading::*;
use super::*;
use crate::config::SearchConfig;
use std::fs;

struct Space {
    reader: std::cell::RefCell<Reader>,
}

impl Space {
    fn with(name: &str, text: &str) -> Self {
        let reader = Reader::new(name, text);
        Self {
            reader: reader.into(),
        }
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.reader.borrow().dir.path().join(name)
    }

    fn call(&self, tool: &str, input: serde_json::Value) -> Result<String> {
        let files = &self.reader.borrow().manager.tool_operator;
        call_tool_routing_with_config(files, tool, &input, &SearchConfig::default())
    }

    /// What another conversation in the same folder works with.
    fn other(&self) -> ToolOperator {
        ToolOperator::new(self.path(""))
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    /// The lines that `read_file` shows. Models leave the `\r` at the end of a line out.
    fn shown(&self, name: &str, offset: usize, limit: usize) -> String {
        let mut reader = self.reader.borrow_mut();
        assert_eq!(reader.path, name);
        let id = reader.read(offset, limit);
        reader.answered();
        let text = reader.seen(&id);
        payload(&text).lines().collect::<Vec<_>>().join("\n")
    }
}

/// Source text with tabs, spaces at line ends, empty lines, long lines and letters of two and four
/// bytes. Every fourth line repeats all over the file.
fn source(lines: usize) -> String {
    let line = |n: usize| match n % 12 {
        0 => format!("fn step_{n}(value: u32) -> u32 {{"),
        1 | 5 => "    let value = value + 1;".to_string(),
        2 => format!("\tlet name = \"é🦀 {n}\";  "),
        3 | 7 => String::new(),
        6 => format!("    // {n} {}", "long ".repeat(60)),
        11 => "}".to_string(),
        _ => format!("    let item_{n} = {n};"),
    };
    (1..=lines).map(|n| line(n) + "\n").collect()
}

#[test]
fn an_edit_changes_one_place_and_no_other_byte() {
    for (lines, end, last) in [
        (60, "\n", "\n"),
        (3_000, "\n", "\n"),
        (60_000, "\n", ""),
        (3_000, "\r\n", "\r\n"),
        (60_000, "\r\n", ""),
    ] {
        let before = source(lines).trim_end().replace('\n', end) + last;
        for (start, count) in [(1, 3), (lines / 2, 1), (lines / 2, 12), (lines - 12, 13)] {
            let space = Space::with("big.rs", &before);
            let name = format!(
                "{} bytes, line end {end:?}, {count} lines from {start}",
                before.len()
            );
            let old = space.shown("big.rs", start, count);
            assert_eq!(old.split('\n').count(), count, "{name}");
            let new = old.replacen("value", "result", 1) + "\n    // changed";
            let input = json!({ "path": "big.rs", "old_str": old, "new_str": new });
            let told = space.call("edit_file", input).map_err(|e| e.to_string());
            let after = before
                .split(end)
                .enumerate()
                .map(|(n, line)| (n + 1, line.to_string()))
                .collect::<Vec<_>>();
            let (head, rest) = after.split_at(start - 1);
            let (_, tail) = rest.split_at(count);
            let text =
                |part: &[(usize, String)]| part.iter().map(|(_, l)| l.clone()).collect::<Vec<_>>();
            let mut wanted = text(head);
            wanted.extend(new.split('\n').map(str::to_string));
            wanted.extend(text(tail));
            assert!(told.is_ok(), "{name}: {told:?}");
            assert!(
                space.text("big.rs") == wanted.join(end),
                "{name}: other bytes"
            );
        }
    }
}

/// The model read two parts, and each holds the old text once. Nothing says which one it means.
#[test]
fn a_text_that_was_shown_twice_is_not_changed_at_a_guess() {
    let before = source(3_000);
    let space = Space::with("big.rs", &before);
    for offset in [10, 1_498] {
        let shown = space.shown("big.rs", offset, 3);
        assert_eq!(shown.lines().filter(|line| *line == "}").count(), 1);
    }
    let input = json!({ "path": "big.rs", "old_str": "}", "new_str": "} // end" });
    let told = space.call("edit_file", input);
    let changed = space.text("big.rs");
    let at = before
        .lines()
        .zip(changed.lines())
        .position(|(a, b)| a != b);
    assert!(
        told.is_err(),
        "changed line {:?}: {told:?}",
        at.map(|n| n + 1)
    );
    assert_eq!(changed, before);
}

/// The list of read lines was one for the whole process, and every new pulse emptied it.
#[tokio::test]
async fn a_pulse_of_another_conversation_takes_no_read_away() {
    let before = source(3_000);
    for offsets in [[10, 1_498], [1_498, 10]] {
        let space = Space::with("big.rs", &before);
        for (turn, offset) in offsets.into_iter().enumerate() {
            space.shown("big.rs", offset, 3);
            if turn == 0 {
                let answer = plain_text_round("msg_other", "Done.");
                let client = crate::api::mock_client::MockApiClient::new(vec![answer]);
                let client = ApiClient::new_mock(Arc::new(client));
                let mut other = ConversationManager::new(client, space.other());
                other.send_message("hello".into(), None).await.unwrap();
            }
        }
        let input = json!({ "path": "big.rs", "old_str": "}", "new_str": "} // end" });
        let told = space.call("edit_file", input);
        assert!(told.is_err(), "{offsets:?}: {told:?}");
        assert_eq!(space.text("big.rs"), before);
    }
}

#[test]
fn a_text_that_is_not_in_the_file_leads_to_the_place_that_was_meant() {
    let before = source(3_000);
    let space = Space::with("big.rs", &before);
    let old = space.shown("big.rs", 1_502, 1);
    let input = json!({ "path": "big.rs", "old_str": old.trim_end().replace('\t', "    "), "new_str": "x" });
    let told = space.call("edit_file", input).unwrap_err().to_string();
    assert_eq!(space.text("big.rs"), before);
    assert!(told.contains("line 1502"), "{told}");
}

#[test]
fn a_search_says_when_there_is_more_and_when_there_is_nothing() {
    let space = Space::with("big.rs", &source(3_000));
    let told = space
        .call("search_files", json!({ "query": "let value" }))
        .unwrap();
    assert!(told.lines().count() >= 30);
    assert!(told.contains("more"), "{}", told.lines().last().unwrap());
    for (tool, input) in [
        ("search_files", json!({ "query": "nowhere" })),
        ("search_content", json!({ "query": "nowhere" })),
        ("find_files", json!({ "name_glob": "nowhere*" })),
        ("glob_files", json!({ "pattern": "nowhere*" })),
    ] {
        let told = space.call(tool, input).unwrap();
        assert!(!told.trim().is_empty(), "{tool} says nothing");
    }
}

#[cfg(unix)]
#[test]
fn a_new_text_for_a_file_keeps_its_rights_and_the_files_beside_it() {
    use std::os::unix::fs::PermissionsExt;
    let space = Space::with("run.sh", "echo 1\n");
    let path = |name| space.path(name);
    fs::set_permissions(path("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(path("run.tmp"), "mine").unwrap();
    let input = json!({ "path": "run.sh", "patch": "@@ -1 +1 @@\n-echo 1\n+echo 2\n" });
    space.call("apply_patch", input).unwrap();
    assert_eq!(space.text("run.sh"), "echo 2\n");
    let mode = fs::metadata(path("run.sh")).unwrap().permissions().mode() & 0o777;
    let beside = fs::read_to_string(path("run.tmp")).unwrap_or("gone".into());
    assert_eq!((mode, beside.as_str()), (0o755, "mine"));
}

#[test]
fn an_empty_search_leads_to_the_words_of_its_text() {
    let source = "fn default_rules() {\n    rules.insert(\n        Capability::Network,\n    );\n}\n// a task\n";
    let space = Space::with("rules.rs", source);
    fs::write(
        space.path("other.md"),
        "default".to_string() + &"\n".repeat(20) + "rule\n",
    )
    .unwrap();
    let ask = |tool, query| space.call(tool, json!({ "query": query })).unwrap();
    for tool in ["search_files", "search_content"] {
        // A name has both words. Words with many lines between them are not together.
        let told = ask(tool, "default rule");
        assert!(told.contains("\nrules.rs:1:fn default_rules() {"), "{told}");
        assert!(!told.contains("other.md"), "{told}");
        // Two of the three words are on two lines.
        let told = ask(tool, "network access rules");
        assert!(told.contains("2 of its 3 words"), "{told}");
        assert!(told.ends_with("\nrules.rs:2-3"), "{told}");
        // "ask" is in "task", but it is no word there.
        let told = ask(tool, "asks default");
        assert!(told.contains("Search for one word"), "{told}");
        assert_eq!(ask(tool, "nowhere"), "No matches found.");
        // The text itself still comes first and alone.
        let told = ask(tool, "a task");
        assert!(told.starts_with("rules.rs:6:"), "{told}");
        assert_eq!(told.lines().count(), 1, "{told}");
    }
    let many = "default rules\n".replace(' ', "_").repeat(12);
    fs::write(space.path("rules.rs"), many).unwrap();
    let told = ask("search_files", "default rule");
    assert_eq!(told.lines().count(), 12, "{told}");
    assert!(told.ends_with("there are more)"), "{told}");
}

/// Many short matches in one file: all of them, or a word that there are more.
#[test]
fn a_file_with_many_matches_is_not_cut_in_silence() {
    for (count, all) in [(600, true), (80_000, false)] {
        let space = Space::with("many.txt", &"needle\n".repeat(count));
        let told = space.call("search_content", json!({ "query": "needle" }));
        let told = told.unwrap();
        let shown = told
            .lines()
            .filter(|line| line.ends_with(": needle"))
            .count();
        assert_eq!(shown == count, all, "{shown} of {count}");
        assert_eq!(told.contains("there are more"), !all, "{shown} of {count}");
    }
}
