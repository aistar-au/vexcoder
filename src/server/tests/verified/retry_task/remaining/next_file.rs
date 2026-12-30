use super::*;

const SCAN: &str = "src/tools/scan.rs";
const PAGES: &str = "src/tools/pages.rs";
const PATCH: &str = "src/tools/operator/patch.rs";
type Rename<'a> = (&'a str, &'a str, &'a str, &'a str, &'a [usize]);
const RULES: [Rename<'_>; 6] = [
    (SCAN, "open", "unfinished", "size", &[300, 304, 307]),
    (PAGES, "ends", "line_ends", "last_line", &[279, 280]),
    (PATCH, "had_end", "ended", "patched", &[39, 48]),
    (SCAN, "before", "seen_before", "line", &[283, 287]),
    (PAGES, "last", "final_line", "next", &[304, 308]),
    (SCAN, "half", "around", "shown", &[244, 245, 248]),
];

const NEXT: &str = "Next, in src/tools/operator/patch.rs: rename had_end to ended in these lines, one line per edit:";
const READ: &str = "Read src/tools/operator/patch.rs with read_file before editing.";
const REASON: &str = "Line 328 is outside the requested function.";
const FINISHED: &str = "The rename of last in next is finished.";

// Windows Messages 901, 04180531, task-edit/1/tx_15_0001.
// Manifest SHA-256 7a410b29ca21279145bb831cccc9016275bbc3d837cb2d21cf79f5912de559dc.
const RECORDED: &str = r"Updated snippet in src/tools/pages.rs at line 304.
Next, in src/tools/operator/patch.rs: rename had_end to ended in these lines, one line per edit:
39:     let had_end = old.last().is_none_…
48: … next, mut open_end) = (0, !had_end);
Read src/tools/operator/patch.rs with read_file before editing.";

fn change(api: ModelProtocol, source: &str, n: usize) -> String {
    let (path, old, new, _, rows) = RULES[n];
    let first = rows[0];
    let mut lines: Vec<_> = source
        .lines()
        .skip(first - 1)
        .take(rows.last().unwrap() - first + 1)
        .map(String::from)
        .collect();
    let before = lines.join("\n");
    for row in rows {
        let line = &mut lines[row - first];
        *line = line.replacen(old, new, 1);
    }
    tool_reply(
        api,
        &format!("edit{n}"),
        "edit_file",
        json!({"path":path,"old_str":before,"new_str":lines.join("\n")}),
    )
}

async fn replay(api: ModelProtocol, read: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    declared_rename(root);
    let files = crate::server::tests::repairs::fixtures().await;
    std::fs::create_dir_all(root.join("src/tools/operator")).unwrap();
    for (file, text) in [
        (PAGES, &files.pages_source),
        (PATCH, &files.patch_source),
        (SCAN, &files.scan_source),
    ] {
        std::fs::write(root.join(file), text).unwrap();
    }
    let instruction = RULES
        .iter()
        .map(|(path, old, new, scope, _)| format!("Rename {old} to {new} in {scope} in {path}."))
        .collect::<Vec<_>>()
        .join("\n");
    let mut task = format!("[task]\nintent='edit'\nskill='rename'\ninstruction={instruction:?}\n");
    for (file, old, new, scope, _) in RULES {
        task.push_str(&format!("[[task.bindings]]\nfile='{file}'\nidentifier='{old}'\nreplacement='{new}'\nscope={{function='{scope}'}}\n"));
    }
    let mut replies = vec![];
    for n in [0, 3, 5, 1] {
        let source = if n == 1 {
            &files.pages_source
        } else {
            &files.scan_source
        };
        replies.push(change(api, source, n));
    }
    let current = tool_reply(
        api,
        "current",
        "read_file",
        json!({"path":PATCH,"offset":39,"limit":10}),
    );
    if read {
        replies.push(current.clone());
    }
    replies.push(change(api, &files.pages_source, 4));
    let success = replies.len();
    let wrong = "        let last = self.last_line(first, end);";
    assert_eq!(files.pages_source.lines().nth(327), Some(wrong));
    replies.push(tool_reply(
        api,
        "wrong_scope_call",
        "edit_file",
        json!({"path":PAGES,"old_str":wrong,"new_str":wrong.replace("let last","let final_line")}),
    ));
    if !read {
        replies.push(current);
    }
    replies.push(change(api, &files.patch_source, 2));
    let (prompts, events) = run(root, api, task, replies).await;
    let failed: Vec<_> = events
        .iter()
        .filter(|s| s["type"] == "tool_call_failed")
        .collect();
    assert_eq!(failed.len(), 1, "{api:?} {failed:?}");
    let refusal = failed[0]["output"].as_str().unwrap();
    assert!(
        refusal.starts_with(&format!("{REASON}\n{FINISHED}\n")),
        "{refusal}"
    );
    let updated = result(&prompts[success]);
    assert!(updated.starts_with("Updated snippet"), "{updated}");
    if !read {
        assert_eq!(RECORDED.chars().count(), 297);
        assert_eq!(updated.lines().next(), RECORDED.lines().next());
        assert_ne!(updated, RECORDED, "task-edit/1/tx_15_0001");
    }
    for text in [updated, refusal] {
        assert!(text.contains(NEXT), "{text}");
        assert_eq!(text.contains(READ), !read, "{text}");
        assert!(text.chars().count() <= 300, "{text}");
        for n in [39, 48] {
            let full = files.patch_source.lines().nth(n - 1).unwrap();
            let row = text
                .lines()
                .find(|s| s.starts_with(&n.to_string()))
                .unwrap();
            let exact = format!("{n}: {full}");
            assert!(row == n.to_string() || row == exact, "{row}");
            if read && text == updated {
                assert_eq!(row, exact);
            }
        }
    }
    let later = &prompts[success + 1];
    assert!(!later["messages"].to_string().contains("wrong_scope_call"));
    assert_eq!(result(later).matches(NEXT).count(), 1, "{}", result(later));
    assert!(result(later).ends_with(refusal), "{}", result(later));
    assert_eq!(events.last().unwrap()["status"], "completed");
    assert_eq!(
        std::fs::read_to_string(root.join(PAGES))
            .unwrap()
            .lines()
            .nth(327),
        Some(wrong)
    );
    assert!(
        std::fs::read_to_string(root.join(PATCH)).unwrap()
            == files.patch_source.replace("had_end", "ended")
    );
    assert_eq!(
        std::fs::read_to_string(root.join("checks")).unwrap(),
        "checked\n"
    );
}

#[tokio::test]
async fn tx_15_0001_next_file_lists_exact_lines_or_numbers() {
    for api in APIS {
        replay(api, false).await;
    }
}

#[tokio::test]
async fn finished_pages_rename_keeps_the_current_patch_read() {
    for api in APIS {
        replay(api, true).await;
    }
}

#[tokio::test]
async fn next_file_follows_declaration_order_and_preserves_long_names() {
    for api in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let mut task = declared_rename(root);
        let first = format!("z{}.rs", "long_".repeat(20));
        let second = "b.rs";
        // The first file occurs again after b.rs. Its first rename is already complete.
        let mut instruction = format!("Rename a to b in a.rs. Rename x to y in {first}.");
        task.push_str(&format!("\n[[task.bindings]]\nfile='{first}'\nidentifier='x'\nreplacement='y'\nscope={{function='f'}}"));
        let mut replies = vec![edit(
            api,
            "finish",
            "let a=0;use_it(a);",
            "let b=0;use_it(b);",
        )];
        replies.insert(
            0,
            tool_reply(
                api,
                "earlier",
                "edit_file",
                json!({"path":first,"old_str":"let x=0;","new_str":"let y=0;"}),
            ),
        );
        let old = "old_identifier";
        let new = "replacement_identifier";
        for path in [second, first.as_str()] {
            task.push_str(&format!("\n[[task.bindings]]\nfile='{path}'\nidentifier='{old}'\nreplacement='{new}'\nscope={{function='f'}}"));
        }
        for (i, path) in [first.as_str(), second].iter().enumerate() {
            instruction.push_str(&format!(" Rename {old} to {new} in {path}."));
            let line = format!("let {old}=0;");
            std::fs::write(root.join(path), format!("fn f(){{let x=0;{line}}}\n")).unwrap();
            replies.push(tool_reply(
                api,
                &format!("change{i}"),
                "edit_file",
                json!({"path":path,"old_str":line,"new_str":line.replace(old,new)}),
            ));
        }
        let (prompts, events) = run(
            root,
            api,
            task.replace("Rename a to b in a.rs.", &instruction),
            replies,
        )
        .await;
        let notice = result(&prompts[2]);
        assert!(
            notice.contains(&format!("Read {first} with read_file before editing.")),
            "{notice}"
        );
        assert!(notice.contains(&format!("{old} to {new}")), "{notice}");
        assert!(
            notice.lines().any(|s| s == "1" || s.starts_with("1: "))
                && notice.chars().count() <= 300,
            "{notice}"
        );
        assert!(result(&prompts[3]).contains("Next, in b.rs:"));
        assert_eq!(events.last().unwrap()["status"], "completed");
    }
}

#[tokio::test]
async fn next_file_uses_a_current_read_without_paging() {
    for api in APIS {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let mut task = declared_rename(root).replace(
            "Rename a to b in a.rs.",
            "Rename a to b in a.rs. Rename c to d in z.rs.",
        );
        task.push_str("\n[[task.bindings]]\nfile='z.rs'\nidentifier='c'\nreplacement='d'\nscope={function='f'}");
        std::fs::write(root.join("z.rs"), "fn f(){let c=0;}\n").unwrap();
        let replies = vec![
            tool_reply(api, "read", "read_file", json!({"path":"z.rs"})),
            edit(api, "first", "let a=0;use_it(a);", "let b=0;use_it(b);"),
            tool_reply(
                api,
                "last",
                "edit_file",
                json!({"path":"z.rs","old_str":"let c=0;","new_str":"let d=0;"}),
            ),
        ];
        let mut config = Config::default_for_tui();
        config.working_dir = root.into();
        config.api_client.read_profile.targeted = false;
        let (prompts, events) = scripted(config, api, task, replies).await;
        let notice = result(&prompts[2]);
        assert!(notice.contains("Next, in z.rs: rename c to d"), "{notice}");
        assert!(!notice.contains("Read z.rs"), "{notice}");
        assert_eq!(events.last().unwrap()["status"], "completed");
    }
}
