use super::*;

const FILE: &str = "src/tools/operator/patch.rs";
const DECLARATION: &str = r"    let had_end = old.last().is_none_or(|line| line.ends_with('\n'));";
const USE: &str = "    let (mut next, mut open_end) = (0, !had_end);";
const READ: &str = "Read src/tools/operator/patch.rs with read_file before editing.";
const APART: &str = "Lines 39 and 48 are apart.";

fn joined(api: ModelProtocol, id: &str) -> String {
    let old = format!("{DECLARATION}\n{USE}");
    let new = old.replace("had_end", "ended");
    tool_reply(
        api,
        id,
        "edit_file",
        json!({"path":FILE,"old_str":old,"new_str":new}),
    )
}

async fn setup(root: &Path) -> (String, String) {
    let task = declared_rename(root)
        .replace("a.rs", FILE)
        .replace("Rename a to b", "Rename had_end to ended")
        .replace("identifier='a'", "identifier='had_end'")
        .replace("replacement='b'", "replacement='ended'")
        .replace("function='f'", "function='patched'");
    let source = crate::server::tests::repairs::fixtures().await.patch_source;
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
async fn joined_had_end_lines_apply_once_after_a_current_read() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (task, source) = setup(root).await;
        let (requests, events) =
            run(root, api, task, vec![current(api), joined(api, "rename")]).await;
        assert_eq!(requests.len(), 2);
        assert_eq!(
            events
                .iter()
                .filter(|s| s["type"] == "tool_call_completed" && s["tool_name"] == "edit_file")
                .count(),
            1
        );
        assert!(!events.iter().any(|s| s["type"] == "tool_call_failed"));
        assert_eq!(
            std::fs::read_to_string(root.join(FILE)).unwrap(),
            source.replace("had_end", "ended")
        );
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            "checked\n"
        );
        assert_eq!(events.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn hidden_had_end_refusal_keeps_the_read_reason_and_gap() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (task, source) = setup(root).await;
        let (requests, events) = run(
            root,
            api,
            task,
            vec![joined(api, "early"), current(api), joined(api, "rename")],
        )
        .await;
        let failed = events
            .iter()
            .find(|s| s["type"] == "tool_call_failed")
            .unwrap();
        let notice = failed["output"].as_str().unwrap();
        assert!(
            notice.starts_with(&format!("{READ}\n{APART}\nRename `had_end` to `ended`")),
            "{notice}"
        );
        assert!(
            notice.ends_with(&format!("39: {DECLARATION}\n48: {USE}")),
            "{notice}"
        );
        assert!(notice.chars().count() <= 300);
        assert_eq!(
            events
                .iter()
                .filter(|e| e["type"] == "approval_request" && e["tool_name"] == "edit_file")
                .count(),
            1
        );
        let shown = user_text(&requests[1]);
        assert!(shown.ends_with(notice), "{shown}");
        assert!(!requests[1]["messages"].to_string().contains("old_str"));
        // The read after the refusal must still show both original lines.
        let before = result(&requests[2]);
        assert!(
            before.contains(DECLARATION) && before.contains(USE),
            "{before}"
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| s["type"] == "tool_call_completed" && s["tool_name"] == "edit_file")
                .count(),
            1
        );
        assert_eq!(
            std::fs::read_to_string(root.join(FILE)).unwrap(),
            source.replace("had_end", "ended")
        );
        assert_eq!(events.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn had_end_alias_is_refused_before_approval() {
    for alias_line in [true, false] {
        for api in APIS {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let (task, source) = setup(root).await;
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
            assert!(result(&requests[2]).ends_with(notice));
            assert!(!root.join("checks").exists());
            assert_eq!(events.last().unwrap()["status"], "failed");
        }
    }
}
