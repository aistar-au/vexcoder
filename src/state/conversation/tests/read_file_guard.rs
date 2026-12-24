use super::*;

#[test]
fn missing_read_only_location_prompt_requires_explicit_paths() {
    let prompt = missing_read_only_location_prompt("read_file", &json!({}))
        .expect("must prompt for missing path");
    assert!(prompt.contains("explicit file path") && prompt.contains("[file: ...]"));
    assert!(
        !prompt.contains("src/main.rs"),
        "missing-path guidance should not anchor the model on an unrelated example path"
    );
    assert!(missing_read_only_location_prompt("read_file", &json!({"path":"   "})).is_some());
    assert!(
        missing_read_only_location_prompt("read_file", &json!({"path":"src/calculator.rs"}))
            .is_none()
    );
    assert!(missing_read_only_location_prompt("edit_file", &json!({})).is_none());
}

#[test]
fn read_only_user_request_detection_and_mutating_guard() {
    assert!(is_read_only_user_request("show me calculator.rs"));
    assert!(is_read_only_user_request("what is in src/runtime/loop.rs"));
    assert!(!is_read_only_user_request(
        "add a new function and commit it"
    ));

    let guard = mutating_tool_read_only_conflict_prompt("show the git diff", "write_file");
    assert!(guard.is_some());
    assert!(guard.unwrap().contains("No file changes were made"));

    assert!(mutating_tool_read_only_conflict_prompt("add calculator.rs", "write_file").is_none());
    assert!(
        mutating_tool_read_only_conflict_prompt("read-only inspect src/app.rs", "edit_file")
            .is_some()
    );
}

#[tokio::test]
async fn read_file_missing_path_returns_clarification_not_loop() -> Result<()> {
    let first_sse = vec![
        r#"event: message_start
data: {"type":"message_start","message":{"id":"msg_rp_01","type":"message","role":"assistant","model":"mock-model","content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":10,"output_tokens":1}}}"#.to_string(),
        r#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_rp_01","name":"read_file","input":{}}}"#.to_string(),
        r#"event: content_block_stop
data: {"type":"content_block_stop","index":0}"#.to_string(),
        r#"event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":3}}"#.to_string(),
        r#"event: message_stop
data: {"type":"message_stop"}"#.to_string(),
    ];
    let second_sse = plain_text_round(
        "msg_rp_02",
        "Please specify the file path you want to read.",
    );
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(vec![
            first_sse, second_sse,
        ]))),
        HashMap::new(),
    );
    let final_text = manager
        .send_message("read a file".to_string(), None)
        .await?;
    assert!(
        final_text.contains("file path"),
        "guard response must ask for path; got: {final_text}"
    );
    Ok(())
}

/// Reads as the model does, with the text that goes into the prompt.
fn read_part(
    manager: &mut ConversationManager,
    files: &ToolOperator,
    input: serde_json::Value,
) -> String {
    let result = crate::state::conversation::tools::call_tool_routing(files, "read_file", &input);
    manager.format_tool_result_for_history("read_file", &input, &result, true)
}

#[test]
fn next_offset_of_each_part_leads_to_every_line_of_a_long_file() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let dir = tempfile::tempdir().unwrap();
    let lines: Vec<String> = (1..=420).map(|n| format!("line number {n}")).collect();
    std::fs::write(dir.path().join("long.toml"), lines.join("\n")).unwrap();
    let files = ToolOperator::new(dir.path().to_path_buf());
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );

    let (mut offset, mut seen) = (1, Vec::new());
    loop {
        let input = match offset {
            1 => json!({"path": "long.toml"}),
            _ => json!({"path": "long.toml", "offset": offset}),
        };
        let text = read_part(&mut manager, &files, input);
        assert!(!text.contains("changed"), "the file is the same: {text}");
        let numbered = text.lines().filter_map(|line| line.split_once('\t'));
        let part: Vec<String> = numbered.map(|(_, line)| line.to_string()).collect();
        let (first, last) = (seen.len() + 1, seen.len() + part.len());
        let summary = format!("Read long.toml lines {first}-{last} of 420: ");
        assert!(text.starts_with(&summary), "{text}");
        assert!(text.contains(&format!(", {} lines.", part.len())), "{text}");
        seen.extend(part);

        let next = text
            .split_once(", next offset ")
            .and_then(|(_, rest)| rest.split_once(")\n"));
        let Some((next, _)) = next else { break };
        assert_eq!(next.parse::<usize>().unwrap(), last + 1);
        offset = last + 1;
    }
    assert_eq!(seen, lines);
    assert!(offset > 1, "the file must need more than one part");
}

#[test]
fn a_part_is_compared_with_the_same_part_only() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "one\ntwo\nthree\nfour").unwrap();
    let files = ToolOperator::new(dir.path().to_path_buf());
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );
    let start = json!({"path": "a.txt", "limit": 2});
    let end = json!({"path": "a.txt", "offset": 3});

    let text = read_part(&mut manager, &files, start.clone());
    assert!(text.contains("(showing lines 1-2 of 4, next offset 3)"));
    let text = read_part(&mut manager, &files, end.clone());
    assert!(text.contains("(showing lines 3-4 of 4)") && text.contains("three"));
    assert!(!text.contains("changed"), "{text}");
    let text = read_part(&mut manager, &files, start.clone());
    assert!(text.starts_with("No changes since last read of a.txt lines 1-2 of 4 "));

    std::fs::write(&file, "one\n2\nthree\nfour").unwrap();
    let text = read_part(&mut manager, &files, start);
    assert!(text.contains("content changed") && text.contains("2\n"));
    let text = read_part(&mut manager, &files, end);
    assert!(text.starts_with("No changes since last read of a.txt lines 3-4 of 4 "));
}
