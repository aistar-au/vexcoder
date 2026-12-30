use super::*;
use crate::runtime::task_document::PulseEntry;
use crate::state::ToolStatus;

#[test]
fn test_conversation_module_structure() {
    let _ = std::any::TypeId::of::<ConversationManager>();
    let _ = std::any::TypeId::of::<ConversationStreamUpdate>();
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

pub(super) fn checked_read(id: &str, name: &str, input: serde_json::Value) -> Result<CheckedCall> {
    CheckedCall::new(
        id,
        name,
        input,
        crate::api::stream::text_normaliser::ArgumentSource::Json,
        crate::runtime::ToolPolicy::Full,
        &[],
    )
    .map_err(anyhow::Error::msg)
}

impl ConversationManager {
    pub(super) async fn parallel_reads(
        &mut self,
        calls: &[ContentBlock],
        timeout: Duration,
    ) -> Vec<super::core::CompletedToolCall> {
        let calls: Vec<_> = calls
            .iter()
            .map(|call| {
                let ContentBlock::ToolUse {
                    id, name, input, ..
                } = call
                else {
                    panic!("expected a call")
                };
                checked_read(id, name, input.clone()).unwrap()
            })
            .collect();
        self.execute_parallel_tool_round(
            &calls.iter().collect::<Vec<_>>(),
            "read",
            timeout,
            true,
            None,
        )
        .await
    }
}
