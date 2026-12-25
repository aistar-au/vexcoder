//! Edits and searches in files that are larger than the window. The model sees only parts of such a
//! file, so each test takes the old text from what `read_file` showed, as a model does.
use super::*;
use crate::config::SearchConfig;
use crate::tools::pulse_ledger::{clear_pulse_ledger, lock_pulse_ledger_for_tests};
use std::fs;

struct Space {
    dir: TempDir,
    files: ToolOperator,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Space {
    fn new() -> Self {
        let lock = lock_pulse_ledger_for_tests();
        clear_pulse_ledger();
        let dir = TempDir::new().unwrap();
        let files = ToolOperator::new(dir.path().to_path_buf());
        Self {
            dir,
            files,
            _lock: lock,
        }
    }

    fn with(name: &str, text: &str) -> Self {
        let space = Self::new();
        fs::write(space.dir.path().join(name), text).unwrap();
        space
    }

    fn call(&self, tool: &str, input: serde_json::Value) -> Result<String> {
        let config = SearchConfig::default();
        call_tool_routing_with_config(&self.files, tool, &input, &config, 20_000)
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.dir.path().join(name)).unwrap()
    }

    /// The lines that `read_file` shows, without their numbers.
    fn shown(&self, name: &str, offset: usize, limit: usize) -> String {
        let part = json!({ "path": name, "offset": offset, "limit": limit });
        let part = self.call("read_file", part).unwrap();
        let lines = part.lines().filter_map(|line| line.split_once('\t'));
        lines.map(|(_, line)| line).collect::<Vec<_>>().join("\n")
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
    let path = |name| space.dir.path().join(name);
    fs::set_permissions(path("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(path("run.tmp"), "mine").unwrap();
    let input = json!({ "path": "run.sh", "content": "echo 2\n" });
    space.call("apply_patch", input).unwrap();
    assert_eq!(space.text("run.sh"), "echo 2\n");
    let mode = fs::metadata(path("run.sh")).unwrap().permissions().mode() & 0o777;
    let beside = fs::read_to_string(path("run.tmp")).unwrap_or("gone".into());
    assert_eq!((mode, beside.as_str()), (0o755, "mine"));
}

#[test]
fn a_diff_does_not_become_the_file() {
    let change = "@@ -1 +1 @@\n-one\n+two\n";
    let files = "--- a/notes.txt\n+++ b/notes.txt\n";
    let diffs = [
        format!("diff --git a/notes.txt b/notes.txt\n{files}{change}"),
        format!("\n{files}{change}"),
        change.to_string(),
        "*** Begin Patch\n*** Update File: notes.txt\n-one\n+two\n*** End Patch\n".to_string(),
    ];
    for diff in diffs {
        let space = Space::with("notes.txt", "one\n");
        let input = |path| json!({ "path": path, "content": diff });
        let told = space.call("apply_patch", input("notes.txt")).unwrap_err();
        assert!(told.to_string().contains("edit_file"), "{told}");
        assert_eq!(space.text("notes.txt"), "one\n");
        space.call("apply_patch", input("change.patch")).unwrap();
        assert_eq!(space.text("change.patch"), diff);
    }
    let space = Space::with("page.md", "one\n");
    let page = "---\ntitle: one\n---\n";
    let input = json!({ "path": "page.md", "content": page });
    space.call("apply_patch", input).unwrap();
    assert_eq!(space.text("page.md"), page);
}

#[test]
fn an_empty_search_leads_to_the_words_of_its_text() {
    let source = "fn default_rules() {\n    rules.insert(\n        Capability::Network,\n    );\n}\n// a task\n";
    let space = Space::with("rules.rs", source);
    fs::write(
        space.dir.path().join("other.md"),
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
    fs::write(space.dir.path().join("rules.rs"), many).unwrap();
    let told = ask("search_files", "default rule");
    assert_eq!(told.lines().count(), 12, "{told}");
    assert!(told.ends_with("there are more)"), "{told}");
}
