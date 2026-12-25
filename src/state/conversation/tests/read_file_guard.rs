use super::*;
use crate::config::SearchConfig;
use crate::state::conversation::tools::routing::call_tool_routing_with_config;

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
    let room = max_read_chars(true, &input);
    let search = SearchConfig::default();
    let result = call_tool_routing_with_config(files, "read_file", &input, &search, room);
    let text = manager.format_tool_result_for_history("read_file", &input, &result, true);
    truncate_for_history(
        &text,
        resolve_history_limits(true).max_tool_result_history_chars,
    )
}

fn next_offset_leads_to_every_line(lines: &[String]) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("long.toml"), lines.join("\n")).unwrap();
    let files = ToolOperator::new(dir.path().to_path_buf());
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );

    let total = lines.len();
    let (mut offset, mut seen) = (1, Vec::new());
    loop {
        let input = match offset {
            1 => json!({"path": "long.toml"}),
            _ => json!({"path": "long.toml", "offset": offset}),
        };
        let text = read_part(&mut manager, &files, input);
        assert!(!text.contains("chars omitted"), "a part has a gap: {text}");
        assert!(!text.contains("changed"), "the file is the same: {text}");
        let numbered = text.lines().filter_map(|line| line.split_once('\t'));
        let part: Vec<String> = numbered.map(|(_, line)| line.to_string()).collect();
        let (first, last) = (seen.len() + 1, seen.len() + part.len());
        let summary = format!("Read long.toml lines {first}-{last} of {total}: ");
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
fn next_offset_of_each_part_leads_to_every_line_of_a_long_file() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let short: Vec<String> = (1..=420).map(|n| format!("line number {n}")).collect();
    next_offset_leads_to_every_line(&short);
    // Fifty of these do not fit into one result.
    let long: Vec<String> = (1..=120)
        .map(|n| format!("{n} {}", "ä".repeat(n)))
        .collect();
    next_offset_leads_to_every_line(&long);
    // This file is short enough for one part, but its lines are not.
    next_offset_leads_to_every_line(&long[90..]);
}

#[test]
fn a_line_that_is_longer_than_a_result_is_cut_where_the_model_sees_it() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let dir = tempfile::tempdir().unwrap();
    let text = format!("{}\nthe second line", "x".repeat(9_000));
    std::fs::write(dir.path().join("wide.txt"), text).unwrap();
    let files = ToolOperator::new(dir.path().to_path_buf());
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );
    let text = read_part(&mut manager, &files, json!({"path": "wide.txt"}));
    assert!(text.contains("(showing lines 1-1 of 2, next offset 2)") && text.contains("omitted"));
    let text = read_part(
        &mut manager,
        &files,
        json!({"path": "wide.txt", "offset": 2}),
    );
    assert!(text.contains("the second line") && !text.contains("omitted"));
}

#[test]
fn the_text_around_a_read_fits_into_its_reserve() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    let manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );
    let most = usize::pow(10, 7) - 1;
    let summary = crate::tool_preview::ReadFileRollupSummary::Changed {
        before_chars: most,
        before_lines: most,
        after_chars: most,
        after_lines: most,
    };
    let label = format!("a.txt lines {most}-{most} of {most}");
    let frame = manager.format_read_file_result_for_model_context(&label, "", summary);
    let limit = resolve_history_limits(true).max_tool_result_history_chars;
    let room = max_read_chars(true, &json!({"path": "a.txt"}));
    assert!(room + frame.len() <= limit, "{} chars", frame.len());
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

/// A model that read "0 lines, offset 1 is past end" took the file for missing and wrote it anew.
#[test]
fn an_empty_file_is_there_and_empty() {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("__init__.py"), "").unwrap();
    std::fs::write(dir.path().join("three.txt"), "one\ntwo\nthree\n").unwrap();
    let files = ToolOperator::new(dir.path().to_path_buf());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let mut manager = ConversationManager::new(client, files.clone());
    let mut told = |input: serde_json::Value| {
        let config = SearchConfig::default();
        let result = call_tool_routing_with_config(&files, "read_file", &input, &config, 20_000);
        manager.format_tool_result_for_history("read_file", &input, &result, true)
    };
    let empty = "Read __init__.py: no lines to show, the file exists and is empty.";
    assert_eq!(told(json!({"path": "__init__.py"})), empty);
    assert_eq!(told(json!({"path": "__init__.py", "offset": 4})), empty);
    assert_eq!(
        told(json!({"path": "three.txt", "offset": 5})),
        "Read three.txt: no lines to show, the file has 3 lines, offset 5 is past end."
    );
    assert!(told(json!({"path": "three.txt"})).contains("3\tthree"));
}
