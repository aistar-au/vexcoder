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
