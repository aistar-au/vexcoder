use super::*;
use crate::runtime::task_document::PulseEntry;
use crate::state::ToolStatus;

#[test]
fn test_conversation_module_structure() {
    let _ = std::any::TypeId::of::<ConversationManager>();
    let _ = std::any::TypeId::of::<UiUpdate>();
    let _ = std::any::TypeId::of::<ToolApprovalRequest>();

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

    assert!(
        manifest_dir
            .join("src/state/conversation/state.rs")
            .exists()
    );
    assert!(manifest_dir.join("src/state/conversation/core.rs").exists());
    assert!(
        manifest_dir
            .join("src/state/conversation/send_message.rs")
            .exists()
    );
    assert!(manifest_dir.join("src/state/conversation/tools").is_dir());
    assert!(
        manifest_dir
            .join("src/state/conversation/tools/mod.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/tools/config.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/tools/routing.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/tools/formatting.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/tools/index.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/tools/validation.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/streaming.rs")
            .exists()
    );
    assert!(
        manifest_dir
            .join("src/state/conversation/history.rs")
            .exists()
    );
}

pub(super) fn plain_text_round(message_id: &str, text: &str) -> Vec<String> {
    vec![
        format!(
            r#"event: message_start
data: {{"type":"message_start","message":{{"id":"{message_id}","type":"message","role":"assistant","model":"mock-model","content":[],"stop_reason":null,"stop_sequence":null,"usage":{{"input_tokens":10,"output_tokens":1}}}}}}"#
        ),
        r#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#
            .to_string(),
        format!(
            r#"event: content_block_delta
data: {{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"{text}"}}}}"#
        ),
        r#"event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":9}}"#
            .to_string(),
        r#"event: message_stop
data: {"type":"message_stop"}"#
            .to_string(),
    ]
}

/// Gives every question for approval the same answer and returns the tools that were asked for.
pub(super) fn approval_responder(
    mut rx: mpsc::UnboundedReceiver<UiUpdate>,
    approved: bool,
) -> tokio::task::JoinHandle<Result<Vec<String>>> {
    tokio::spawn(async move {
        let mut names = Vec::new();
        while let Some(update) = rx.recv().await {
            if let UiUpdate::ToolApprovalRequest(req) = update {
                names.push(req.tool_name.clone());
                let _ = req.response_tx.send(approved);
            }
        }
        Ok(names)
    })
}

pub(super) fn round(
    manager: &mut ConversationManager,
    id: &str,
    name: &str,
    input: &str,
    output: &str,
) {
    manager.advance_round_start();
    let entries = &mut manager
        .task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap()
        .entries;
    entries.push(PulseEntry::ToolCall {
        step_id: 0,
        id: id.into(),
        name: name.into(),
        input: json!({ "value": input }),
        status: ToolStatus::Complete,
    });
    entries.push(PulseEntry::ToolResult {
        step_id: 0,
        tool_call_id: id.into(),
        tool_name: None,
        output: output.into(),
        is_error: false,
    });
}

pub(super) fn manager_in_pulse() -> ConversationManager {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        HashMap::new(),
    );
    manager.ensure_task_doc();
    manager.begin_turn_doc("question".into(), PulseToolPolicy::Default);
    manager
}
