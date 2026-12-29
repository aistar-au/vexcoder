use super::*;

const FILE: &str = "src/tools/operator/patch.rs";
const DECLARATION: &str = r"    let had_end = old.last().is_none_or(|line| line.ends_with('\n'));";
const USE: &str = "    let (mut next, mut open_end) = (0, !had_end);";
const APART: &str = "Lines 39 and 48 are apart.";

fn setup(root: &std::path::Path) -> (String, String) {
    let task = declared_rename(root)
        .replace("a.rs", FILE)
        .replace("Rename a to b", "Rename had_end to ended")
        .replace("identifier='a'", "identifier='had_end'")
        .replace("replacement='b'", "replacement='ended'")
        .replace("function='f'", "function='patched'");
    let source = format!(
        "fn patched(){{\n{}{DECLARATION}\n{}{USE}\n}}\n",
        "\n".repeat(37),
        "\n".repeat(8)
    );
    assert_eq!(source.lines().nth(38), Some(DECLARATION));
    assert_eq!(source.lines().nth(47), Some(USE));
    std::fs::create_dir_all(root.join("src/tools/operator")).unwrap();
    std::fs::write(root.join(FILE), &source).unwrap();
    (task, source)
}

fn current(api: ModelProtocol) -> String {
    tool_reply(
        api,
        "current",
        "read_file",
        json!({"path":FILE,"offset":39,"limit":10}),
    )
}

#[tokio::test]
async fn had_end_alias_is_refused_before_approval() {
    for alias_line in [true, false] {
        for api in APIS {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let (task, source) = setup(root);
            let old = source
                .lines()
                .skip(38)
                .take(10)
                .collect::<Vec<_>>()
                .join("\n");
            let new = old
                .replace(
                    DECLARATION,
                    &format!("{DECLARATION}\n    let ended = had_end;"),
                )
                .replace(USE, &USE.replace("had_end", "ended"));
            let new = if alias_line {
                new
            } else {
                old.replace(
                    DECLARATION,
                    &format!("{DECLARATION}\n{}", DECLARATION.replace("had_end", "ended")),
                )
            };
            let alias = tool_reply(
                api,
                "alias",
                "edit_file",
                json!({"path":FILE,"old_str":old,"new_str":new}),
            );
            let (requests, events) = run(
                root,
                api,
                task,
                vec![current(api), alias, done(api), done(api), done(api)],
            )
            .await;
            assert!(
                std::fs::read_to_string(root.join(FILE)).unwrap() == source,
                "{api:?} wrote the alias"
            );
            assert!(
                !events
                    .iter()
                    .any(|e| e["type"] == "approval_request" && e["tool_name"] == "edit_file")
            );
            let failed = events
                .iter()
                .find(|e| e["type"] == "tool_call_failed")
                .unwrap();
            let notice = failed["output"].as_str().unwrap();
            assert!(
                notice.starts_with("This edit adds a line at 40. Change only had_end to ended.")
                    && notice.contains(APART)
                    && notice.chars().count() <= 300,
                "{notice}"
            );
            assert!(latest(&requests[2]).ends_with(notice));
            assert!(!root.join("checks").exists());
            assert_eq!(events.last().unwrap()["status"], "failed");
        }
    }
}
