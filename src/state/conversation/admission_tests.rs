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
