//! `apply_patch` on real source of this repository, held against `git apply`.
use super::*;
use crate::config::SearchConfig;
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;

/// 288 lines. The changed line is there six times.
pub(super) const RULES: &str = "src/runtime/approval.rs";
/// 306 lines.
const FRAMING: &str = "src/api/stream/sse_framing.rs";

/// Written by the model in three live runs, seeds 3, 4 and 5. `git apply` refused it: the hunk has
/// six old lines and says seven, it begins at line 104 and not 102, and its last line has no end.
pub(super) const RECORDED: &str = "\
diff --git a/src/runtime/approval.rs b/src/runtime/approval.rs
index 2a8a9b1..c3d4e5f 100644
--- a/src/runtime/approval.rs
+++ b/src/runtime/approval.rs
@@ -102,7 +102,7 @@ impl FileApprovalPolicy {
         rules.insert(
             Capability::Network,
-            PolicyAction::Prompt(ApprovalScope::Once),
+            PolicyAction::Prompt(ApprovalScope::Session),
         );
         rules.insert(
             Capability::Browser,";

pub(super) fn source(path: &str) -> String {
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap();
    text.replace("\r\n", "\n")
}

/// The check and the tool, as in a round.
pub(super) fn call(dir: &TempDir, path: &str, patch: &str) -> Result<String, String> {
    let mut input = json!({"path": path, "patch": patch});
    check_arguments("apply_patch", &mut input, false, &[])?;
    let files = ToolOperator::new(dir.path().to_path_buf());
    call_tool_routing_with_config(
        &files,
        "apply_patch",
        &input,
        &SearchConfig::default(),
        20_000,
    )
    .map_err(|error| format!("{error:#}"))
}

pub(super) fn with(path: &str, text: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(path).parent().unwrap()).unwrap();
    fs::write(dir.path().join(path), text).unwrap();
    dir
}

pub(super) fn text(dir: &TempDir, path: &str) -> String {
    fs::read_to_string(dir.path().join(path)).unwrap()
}

pub(super) fn git(dir: &TempDir, args: &[&str]) -> String {
    let options = ["-c", "core.autocrlf=false", "-c", "core.safecrlf=false"];
    let run = Command::new("git")
        .args(options)
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(run.status.success(), "git {args:?}: {run:?}");
    String::from_utf8(run.stdout).unwrap()
}

#[test]
fn a_patch_with_wrong_numbers_changes_the_one_place_that_its_lines_name() {
    let before = source(RULES);
    let dir = with(RULES, &before);
    let said = call(&dir, RULES, RECORDED).unwrap();
    let rule = "            Capability::Network,\n            PolicyAction::Prompt(ApprovalScope::";
    assert_eq!(before.matches(&format!("{rule}Once)")).count(), 1);
    let wanted = before.replace(&format!("{rule}Once)"), &format!("{rule}Session)"));
    assert_eq!(text(&dir, RULES), wanted);
    let line = 1 + wanted[..wanted.find(&format!("{rule}Session)")).unwrap()]
        .matches('\n')
        .count();
    let wanted = format!(
        "Applied patch to {RULES} at line {}: 1 added, 1 removed.",
        line + 1
    );
    assert_eq!(said, wanted);
}

#[test]
fn a_patch_of_git_gives_the_bytes_that_git_apply_gives() {
    let whole = source(FRAMING);
    let lines: Vec<&str> = whole.lines().collect();
    let edit = |change: &dyn Fn(usize, &str) -> Vec<String>| {
        let new = lines
            .iter()
            .enumerate()
            .flat_map(|(at, line)| change(at + 1, line));
        new.map(|line| line + "\n").collect::<String>()
    };
    let last = lines.len();
    let edits = [
        edit(&|at, line| {
            vec![if at == 40 {
                format!("{line} // a")
            } else {
                line.into()
            }]
        }),
        edit(&|at, line| match at {
            1 => vec!["// first".into(), line.into()],
            60..=64 => vec![],
            200 => vec![line.into(), String::new(), "// after an empty line".into()],
            _ if at == last => vec![line.into(), "// last".into()],
            _ => vec![line.into()],
        }),
        edit(&|at, line| {
            if at == last {
                vec![]
            } else {
                vec![line.into()]
            }
        }),
        edit(&|at, line| {
            vec![if at == last {
                "// other".into()
            } else {
                line.into()
            }]
        }),
    ];
    let mut compared = 0;
    for after in &edits {
        // Both kinds of line ends, and with and without an end of the last line on each side.
        for (end, open_before, open_after) in [
            ("\n", false, false),
            ("\r\n", false, false),
            ("\n", true, true),
            ("\n", true, false),
            ("\n", false, true),
        ] {
            let form = |text: &str, open: bool| {
                let text = text.replace('\n', end);
                match open {
                    true => text.strip_suffix(end).unwrap().to_string(),
                    false => text,
                }
            };
            let (before, after) = (form(&whole, open_before), form(after, open_after));
            let dir = with(FRAMING, &before);
            git(&dir, &["init", "-q"]);
            git(&dir, &["add", "."]);
            fs::write(dir.path().join(FRAMING), &after).unwrap();
            let patch = git(&dir, &["diff", "--no-ext-diff", "--no-color"]);
            fs::write(dir.path().join("change.patch"), &patch).unwrap();

            fs::write(dir.path().join(FRAMING), &before).unwrap();
            git(&dir, &["apply", "change.patch"]);
            assert_eq!(text(&dir, FRAMING), after, "git apply\n{patch}");
            fs::write(dir.path().join(FRAMING), &before).unwrap();
            call(&dir, FRAMING, &patch).unwrap_or_else(|error| panic!("{error}\n{patch}"));
            assert_eq!(text(&dir, FRAMING), after, "apply_patch\n{patch:?}");
            compared += 1;
        }
    }
    assert_eq!(compared, 20);
}

#[test]
fn a_patch_that_does_not_name_one_place_changes_nothing() {
    let before = source(RULES);
    let once = "             PolicyAction::Prompt(ApprovalScope::Once),";
    let change = format!("-{}\n+            PolicyAction::Allow,", &once[1..]);
    let good = "@@ -7 +7 @@\n-pub enum Capability {\n+pub enum Capability2 {\n";
    for (patch, reason) in [
        // Six rules have this line, and the number in `@@` is of one of them.
        (
            format!("@@ -106 +106 @@\n{change}\n"),
            "times, at lines 90, 94, 98, 102, 106 and more",
        ),
        (
            "@@ -1 +1 @@\n-use nothing;\n+use all;\n".into(),
            "does not fit",
        ),
        // The first hunk fits and the second does not.
        (
            format!("{good}@@ -90 +90 @@\n-gone\n+here\n"),
            "Hunk 2 does not fit",
        ),
        (
            format!("@@ -13 +13 @@\n-    Network,\n+    Net,\n{good}"),
            "in the order of the file",
        ),
        ("@@ -1,0 +1 @@\n+use all;\n".into(), "only new lines"),
        (
            format!("--- a/src/lib.rs\n+++ b/src/lib.rs\n{good}"),
            "the patch is for src/lib.rs",
        ),
        (
            format!("{good}--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n-a\n+b\n"),
            "more than one file",
        ),
        (
            format!("--- a/{RULES}\n+++ /dev/null\n{good}"),
            "does not delete",
        ),
        (
            "@@ -7 +7 @@\n-pub enum Capability {\n+pub enum Capability {\n".into(),
            "changes nothing",
        ),
        (
            "@@ -7 +7 @@\n pub enum Capability {\n".into(),
            "changes nothing",
        ),
        (
            "@@ -7 +7 @@\npub enum Capability {\n".into(),
            "Line 2 of the patch begins with neither",
        ),
        // The whole file, as this tool took it before.
        (
            before.replace("Once", "Session"),
            "no line that begins with @@",
        ),
    ] {
        let dir = with(RULES, &before);
        let said = call(&dir, RULES, &patch).unwrap_err();
        assert!(said.contains(reason), "{reason:?} is not in {said:?}");
        assert_eq!(text(&dir, RULES), before, "{reason}");
    }
    let dir = TempDir::new().unwrap();
    let said = call(&dir, "new.rs", good).unwrap_err();
    assert!(said.contains("does not exist") && !dir.path().join("new.rs").exists());
    let new = "--- /dev/null\n+++ b/src/new.rs\n@@ -0,0 +1,2 @@\n+// new\n+fn new() {}\n";
    call(&dir, "src/new.rs", new).unwrap();
    assert_eq!(text(&dir, "src/new.rs"), "// new\nfn new() {}\n");
}

#[test]
fn an_edit_that_changes_nothing_is_not_reported_as_done() {
    let before = source(RULES);
    let dir = with(RULES, &before);
    let files = ToolOperator::new(dir.path().to_path_buf());
    let line =
        "            Capability::Network,\n            PolicyAction::Prompt(ApprovalScope::Once),";
    let input = json!({"path": RULES, "old_str": line, "new_str": line});
    let config = SearchConfig::default();
    let said = call_tool_routing_with_config(&files, "edit_file", &input, &config, 20_000);
    assert!(said.unwrap_err().to_string().contains("are the same text"));
    assert_eq!(text(&dir, RULES), before);
}
