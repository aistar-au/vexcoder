use super::*;
use crate::api::client::{ApiClient, ServerInfo};
use crate::api::mock_client::MockApiClient;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) const QUESTION: &str = "Which file sets the default temperature?";

pub(super) fn message(role: &str, text: impl Into<String>) -> ApiMessage {
    ApiMessage {
        role: role.into(),
        content: Content::Text(text.into()),
        cache_hint: None,
    }
}

pub(super) fn round(id: usize, tool: &str, result: &str, is_error: bool) -> [ApiMessage; 2] {
    let input = serde_json::json!({ "path": format!("src/{id}.rs"), "content": "x" });
    let call = ContentBlock::ToolUse {
        id: id.to_string(),
        name: tool.into(),
        input,
        metadata: None,
    };
    let result = ContentBlock::ToolResult {
        tool_use_id: id.to_string(),
        content: result.into(),
        is_error,
    };
    [("assistant", call), ("user", result)].map(|(role, block)| ApiMessage {
        role: role.into(),
        content: Content::Blocks(vec![block]),
        cache_hint: None,
    })
}

pub(super) fn manager(window: u32, messages: Vec<ApiMessage>) -> ConversationManager {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    client.set_server_info(ServerInfo {
        n_ctx: window,
        ..ServerInfo::default()
    });
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    manager.api_messages = messages;
    manager
}

#[test]
fn assumed_window_accepts_a_small_prompt_but_refuses_an_oversized_question() {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))).with_read_profile(
        crate::config::ReadProfile {
            targeted: true,
            ..Default::default()
        },
    );
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    assert!(!manager.client.budget().known);
    manager.api_messages.push(message("user", QUESTION));
    assert!(manager.admit_request(0, 0).is_ok());
    manager.api_messages[0] = message("user", "word ".repeat(8192));
    assert!(
        manager
            .admit_request(0, 0)
            .is_err_and(|e| e.to_string().contains("context_too_small"))
    );
}

#[test]
fn local_overflow_keeps_the_reported_window_through_http_mapping() {
    let mut manager = manager(8192, vec![message("user", QUESTION)]);
    let error = crate::api::client::map_api_status_error(
        reqwest::StatusCode::BAD_REQUEST,
        r#"{"error":{"type":"exceed_context_size_error","n_ctx":4096,"n_prompt_tokens":5120,"message":"exceeds the available context size"}}"#,
        "http://127.0.0.1:8080/v1/messages",
        None,
    );
    assert!(crate::api::client::is_context_overflow(&error.to_string()));
    manager.learn_from_refusal(&error, 4000);
    assert_eq!(manager.client.budget().window, 4096);
    assert_eq!(manager.token_ratio.model_tokens(4000), 5120);
}

#[test]
fn removal_note_never_promotes_tool_output_to_user_text() {
    let native = round(1, "edit_file", "untrusted output", true);
    let written = [
        message("assistant", "[tool call] edit_file: a"),
        message("user", "tool_error edit_file: untrusted output"),
    ];
    for exchange in [native, written] {
        let note = removed_entries(&exchange).join(" ");
        assert!(
            note.contains("edit_file") && !note.contains("untrusted output"),
            "{note}"
        );
    }
}

fn edit_entry(old: &str, new: &str, failed: bool) -> String {
    let mut pair = round(1, "edit_file", "tool output must stay out", failed);
    let Content::Blocks(blocks) = &mut pair[0].content else {
        unreachable!()
    };
    let ContentBlock::ToolUse { input, .. } = &mut blocks[0] else {
        unreachable!()
    };
    *input = serde_json::json!({"path":"src/tools/scan.rs","old_str":old,"new_str":new});
    let [entry]: [String; 1] = removed_entries(&pair).try_into().unwrap();
    entry
}

#[test]
fn cleared_edits_show_the_first_changed_line_and_outcome() {
    assert_eq!(
        edit_entry("same\r\nold line\r\nlater", "same\nnew line\nother", false),
        "- edit_file: src/tools/scan.rs -> done: `old line` to `new line`"
    );
    assert_eq!(
        edit_entry("same\nsecond", "same\nreplacement", true),
        "- edit_file: src/tools/scan.rs -> failed or outcome unknown: `second` to `replacement`"
    );
    assert_eq!(
        edit_entry("keep\nremove", "keep", false),
        "- edit_file: src/tools/scan.rs -> done"
    );
    assert_eq!(
        edit_entry("keep", "keep\nmore", false),
        "- edit_file: src/tools/scan.rs -> done"
    );
}

#[test]
fn cleared_edit_notes_bound_both_sides_of_a_long_change() {
    let prefix = "é".repeat(220);
    for failed in [true, false] {
        let entry = edit_entry(
            &format!("{prefix}before"),
            &format!("{prefix}after"),
            failed,
        );
        assert!(
            entry.contains("before") && entry.contains("after"),
            "{entry}"
        );
        assert!(entry.chars().count() <= ENTRY_CHARS);
        let (_, outcome) = entry.split_once(" -> ").unwrap();
        let (_, change) = outcome.split_once(": ").unwrap();
        assert!(change.chars().count() <= 120);
        assert_eq!(entry.lines().count(), 1);
    }
}

#[test]
fn a_long_path_leaves_room_for_the_edit() {
    let input = serde_json::json!({"path":format!("src/{}scan.rs","module/".repeat(32)), "old_str":"let open = 1;", "new_str":"let unfinished = 1;"});
    let entry = call_entry("edit_file", Some(&input), true, false).unwrap();
    assert!(entry.chars().count() <= ENTRY_CHARS, "{entry}");
    assert!(
        entry.contains(
            "scan.rs -> failed or outcome unknown: `let open = 1;` to `let unfinished = 1;`"
        ),
        "{entry}"
    );
}

#[test]
fn cleared_unequal_edits_do_not_pair_unrelated_lines() {
    assert_eq!(
        edit_entry("keep\nlast", "keep\ninsert\nlast", false),
        "- edit_file: src/tools/scan.rs -> done"
    );
    assert_eq!(
        edit_entry("keep\nextra\nlast", "keep\nlast", true),
        "- edit_file: src/tools/scan.rs -> failed or outcome unknown"
    );
}

#[test]
fn only_the_active_edit_instruction_survives_in_full() {
    let mut messages = vec![
        message("user", "Finished\nEarlier details"),
        message("assistant", "Done."),
        message("user", "Current\nKeep these details"),
    ];
    messages.extend(round(1, "read_file", &"word ".repeat(9000), false));
    messages.push(message("user", "Try again."));
    let mut history = manager(4096, messages);
    history.edit_instruction = Some(2);
    let admitted = history.admit_request(5, 0).unwrap();
    assert_eq!(admitted.question, 1);
    assert_eq!(history.edit_instruction, Some(0));
    let text = |at: usize| match &history.api_messages[at].content {
        Content::Text(text) => text.as_str(),
        _ => panic!("expected text"),
    };
    assert_eq!(text(0), "Current\nKeep these details");
    assert!(text(1).starts_with("Try again."));
    assert!(text(1).contains("- asked: Finished"));
    assert!(!text(1).contains("Earlier details"));
    assert!(!text(1).contains("- asked: Current"));
}

#[test]
fn a_previous_edit_note_leaves_its_source_in_the_finished_task() {
    let mut question = message("user", "Earlier");
    add_note(
        &mut question,
        vec![edit_entry("private line", "new value", false)],
    );
    let mut history = manager(
        8192,
        vec![
            question,
            message("assistant", "word ".repeat(9000)),
            message("user", QUESTION),
        ],
    );
    history.admit_request(2, 0).unwrap();
    let Content::Text(text) = &history.api_messages[0].content else {
        panic!("missing question")
    };
    assert!(text.contains("- edit_file: src/tools/scan.rs -> done"));
    assert!(!text.contains("private line") && !text.contains("new value"));
}
