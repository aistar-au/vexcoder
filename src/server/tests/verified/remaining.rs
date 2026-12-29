use super::failures::done;
use super::*;

mod proposal;

fn edit(api: ModelProtocol, id: &str, old: &str, new: &str) -> String {
    tool_reply(
        api,
        id,
        "edit_file",
        json!({"path":"a.rs","old_str":old,"new_str":new}),
    )
}

fn latest(prompt: &Value) -> String {
    let msg = prompt["messages"].as_array().unwrap().last().unwrap();
    let content = &msg["content"];
    content
        .as_str()
        .or_else(|| content[0]["content"].as_str())
        .or_else(|| content[0]["text"].as_str())
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn remaining_lines_follow_refusal_partial_edit_and_retry() {
    for api in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let task = declared_rename(root);
        std::fs::write(
            root.join("a.rs"),
            "fn f(){\n    let a=0;\n\n    use_it(a);\n}\n",
        )
        .unwrap();
        let replies = vec![
            edit(api, "missing", "let a=9;", "let b=9;"),
            edit(api, "partial", "let a=0;", "let b=0;"),
            done(api),
            edit(api, "unread", "use_it(a)", "use_it(b)"),
            tool_reply(api, "read", "read_file", json!({"path":"a.rs"})),
            edit(api, "finish", "use_it(a)", "use_it(b)"),
        ];
        let (requests, frames) = scripted(root, api, task, replies).await;
        let refusal = latest(&requests[1]);
        assert!(
            refusal.contains("not found") && refusal.contains("Lines 2 and 4 are apart."),
            "{refusal}"
        );
        assert!(
            refusal.ends_with("2:     let a=0;\n4:     use_it(a);"),
            "{refusal}"
        );
        assert!(latest(&requests[2]).starts_with("Updated snippet"));
        for req in &requests[2..=4] {
            let text = latest(req);
            assert!(
                text.ends_with(
                    "Rename `a` to `b` in these lines, one line per edit:\n4:     use_it(a);"
                ),
                "{text}"
            );
            assert!(text.chars().count() <= 300);
        }
        assert!(latest(&requests[4]).contains("Read a.rs with read_file before editing."));
        assert_eq!(frames.last().unwrap()["signal"]["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){\n    let b=0;\n\n    use_it(b);\n}\n"
        );
    }
}

#[tokio::test]
async fn cut_rename_uses_the_binding_in_the_edit() {
    for api in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let mut task = declared_rename(root).replace(
            "Rename a to b in a.rs.",
            "Rename a to b and second to third in a.rs.",
        );
        task.push_str("\n[[task.bindings]]\nfile='a.rs'\nidentifier='second'\nreplacement='third'\nscope={function='f'}");
        std::fs::write(root.join("a.rs"), "fn f(){\nlet a=0;\nlet second=0;\n}\n").unwrap();
        let replies = vec![
            cut::cut_with(
                api,
                r#"{"path":"a.rs","old_str":"let second=0;","new_str":"let th"#,
            ),
            tool_reply(api, "read", "read_file", json!({"path":"a.rs"})),
            edit(api, "second", "let second=0;", "let third=0;"),
            tool_reply(
                api,
                "again",
                "read_file",
                json!({"path":"a.rs","offset":2,"limit":1}),
            ),
            edit(api, "first", "let a=0;", "let b=0;"),
        ];
        let (requests, frames) = scripted(root, api, task, replies).await;
        let notice = latest(&requests[1]);
        assert!(notice.starts_with("The last edit was cut off"));
        assert!(
            notice.ends_with(
                "Rename `second` to `third` in these lines, one line per edit:\n3: let second=0;"
            ),
            "{notice}"
        );
        assert!(latest(&requests[3]).ends_with("2: let a=0;"));
        assert_eq!(frames.last().unwrap()["signal"]["status"], "completed");
    }
}
// Windows Messages 901, 04180531, task-edit/1/tx_15_0001.
// Manifest SHA-256 7a410b29ca21279145bb831cccc9016275bbc3d837cb2d21cf79f5912de559dc.
const RECORDED: &str = r"Updated snippet in src/tools/pages.rs at line 304.
Next, in src/tools/operator/patch.rs: rename had_end to ended in these lines, one line per edit:
39:     let had_end = old.last().is_none_…
48: … next, mut open_end) = (0, !had_end);
Read src/tools/operator/patch.rs with read_file before editing.";

#[tokio::test]
async fn tx_15_0001_only_exact_lines_or_numbers_on_retry() {
    assert_eq!(RECORDED.chars().count(), 297);
    for api in APIS {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root)
            .replace("a.rs", "src/tools/operator/patch.rs")
            .replace("a to b", "had_end to ended")
            .replace("identifier='a'", "identifier='had_end'")
            .replace("replacement='b'", "replacement='ended'");
        let path = "src/tools/operator/patch.rs";
        std::fs::create_dir_all(root.join("src/tools/operator")).unwrap();
        let line39 = r"    let had_end = old.last().is_none_or(|line| line.ends_with('\n'));";
        let line48 = "    let (mut next, mut open_end) = (0, !had_end);";
        let text = format!(
            "fn f(){{\n{}{line39}\n{}{line48}\n}}\n",
            "\n".repeat(37),
            "\n".repeat(8)
        );
        std::fs::write(root.join(path), &text).unwrap();
        let replies = vec![
            cut::cut_with(
                api,
                r#"{"path":"src/tools/operator/patch.rs","old_str":"had_end","new_str":"end"#,
            ),
            tool_reply(api, "read", "read_file", json!({"path":path})),
            tool_reply(
                api,
                "repair",
                "apply_patch",
                json!({"path":path,"content":text.replace("had_end","ended")}),
            ),
        ];
        let (requests, events) = scripted(root, api, task, replies).await;
        let notice = latest(&requests[1]);
        assert!(notice.chars().count() <= 300);
        for row in [39, 48] {
            let recorded = RECORDED
                .lines()
                .find(|s| s.starts_with(&row.to_string()))
                .unwrap();
            let source = text.lines().nth(row - 1).unwrap();
            assert_ne!(recorded, format!("{row}: {source}"));
            assert!(
                notice
                    .lines()
                    .any(|s| s == row.to_string() || s == format!("{row}: {source}")),
                "{notice}"
            );
        }
        assert!(notice.contains(&format!("48: {line48}")));
        assert_eq!(events.last().unwrap()["signal"]["status"], "completed");
    }
}
