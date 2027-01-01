use super::*;

// task-edit/1/tx_54_0001 on f302a112, fixture f99afb64.
// Reproduce the last step on a retry. Only the declaration was in the page.
#[tokio::test]
async fn post_edit_and_no_progress_require_current_lines_on_messages() {
    partial_retry(ModelProtocol::MessagesV1).await;
}

#[tokio::test]
async fn post_edit_and_no_progress_require_current_lines_on_chat() {
    partial_retry(ModelProtocol::ChatCompat).await;
}

async fn partial_retry(api: ModelProtocol) {
    let _guard = crate::test_support::ENV_LOCK.lock().await;
    let source = crate::server::tests::repairs::fixtures().await.scan_source;
    let path = "src/tools/scan.rs";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let task = declared_rename(root)
        .replace("[task]", "[task]\nreadback='each_step'")
        .replace("a.rs", path)
        .replace("Rename a to b", "Rename half to around")
        .replace("identifier='a'", "identifier='half'")
        .replace("replacement='b'", "replacement='around'")
        .replace("function='f'", "function='shown'");
    fs::create_dir_all(root.join("src/tools")).unwrap();
    fs::write(root.join(path), &source).unwrap();
    let edit = |id: &str, n: usize| {
        let row = source.lines().nth(n - 1).unwrap();
        change(api, id, path, row, &row.replace("half", "around"))
    };
    let rest = source
        .lines()
        .skip(244)
        .take(4)
        .collect::<Vec<_>>()
        .join("\n");
    let replies = vec![
        done(api),
        read(api, "page", path, 240, 5),
        edit("tx_46_0001", 244),
        // Repeat the pair so two rounds produce no new result.
        edit("tx_48_0001", 245),
        edit("second", 248),
        edit("again", 245),
        edit("last", 248),
        read(api, "current", path, 245, 4),
        change(api, "finish", path, &rest, &rest.replace("half", "around")),
        read(api, "verify", path, 244, 5),
        done(api),
        done(api),
    ];
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    config.api_client.read_profile.context_tokens = Some(4096);
    config.api_client.read_profile.targeted = true;
    config.model_profile.max_tokens = 512;
    let (requests, frames) = scripted_config(config, api, task, replies, 10..=11).await;
    let last = |i: usize| {
        requests[i]["messages"].as_array().unwrap().last().unwrap()["content"].to_string()
    };
    let signals: Vec<_> = frames.iter().map(|f| &f["signal"]).collect();
    assert_eq!(signals.last().unwrap()["status"], "completed");
    assert_eq!(
        signals
            .iter()
            .filter(|s| s["type"] == "approval_request")
            .count(),
        2
    );
    assert!(last(1).contains("offset 244") && last(1).contains("limit 5"));
    assert!(last(3).contains("Updated snippet"));
    assert!(last(4).contains("Read src/tools/scan.rs with read_file"));
    assert!(last(9).contains("offset 244") && last(9).contains("limit 5"));
    for i in [7, 3, 4] {
        let hint = last(i);
        for incompatible in ["Make the edit now", "one line per edit", "ready to edit"] {
            assert!(!hint.contains(incompatible), "{api:?} {hint}");
        }
        assert!(
            hint.contains("read_file") && hint.contains("offset 245") && hint.contains("limit 4"),
            "{api:?} {hint}"
        );
    }
}

#[tokio::test]
async fn partial_first_attempt_can_continue_but_a_complete_step_needs_verification() {
    let _guard = crate::test_support::ENV_LOCK.lock().await;
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root).replace("[task]", "[task]\nreadback='each_step'");
        fs::write(root.join("a.rs"), START).unwrap();
        let cut = done(api)
            .replace("\"stop\"", "\"length\"")
            .replace("end_turn", "max_tokens")
            .replace(r#""DONE""#, r#""The function has a""#);
        let replies = vec![
            read(api, "initial", "a.rs", 1, 4),
            change(api, "declaration", "a.rs", "let a=0;", "let b=0;"),
            change(api, "use", "a.rs", "use_it(a)", "use_it(b)"),
            cut,
            read(api, "verify", "a.rs", 2, 2),
            done(api),
        ];
        let mut config = Config::default_for_tui();
        config.working_dir = root.into();
        config.api_client.read_profile.targeted = true;
        let (requests, frames) = scripted_config(config, api, task, replies, 5..=6).await;
        let after_cut = requests[4]["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .to_string();
        assert!(after_cut.contains("offset 2, limit 2"), "{after_cut}");
        assert!(!after_cut.contains("Make the edit now"));
        assert_eq!(frames.last().unwrap()["signal"]["status"], "completed");
        assert_eq!(fs::read_to_string(root.join("a.rs")).unwrap(), FIRST);
    }
}
