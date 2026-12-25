use super::*;
use crate::api::client::MockStreamProducer;
use crate::api::mock_client::MockApiClient;
use crate::runtime::backend::SignalStream;

mod compaction;
mod local_summary;
mod overflow_retry;
mod pruning;
mod removed;

#[derive(Clone)]
struct OverflowThenSuccessProducer {
    calls: Arc<std::sync::Mutex<usize>>,
    success: MockApiClient,
}

impl MockStreamProducer for OverflowThenSuccessProducer {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        if *calls == 1 {
            return Err(anyhow::anyhow!(
                "request exceeds the available context size (8192 tokens)"
            ));
        }
        self.success.create_mock_stream(messages)
    }
}

#[derive(Clone)]
struct CaptureMessagesThenSuccessProducer {
    calls: Arc<std::sync::Mutex<usize>>,
    seen: Arc<std::sync::Mutex<Vec<ApiMessage>>>,
}

impl MockStreamProducer for CaptureMessagesThenSuccessProducer {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        if *calls == 1 {
            *self.seen.lock().unwrap() = messages.to_vec();
            return structured_tool_call_stream(messages, "nightly.yml");
        }

        text_response_stream(messages, "done")
    }
}

#[derive(Clone)]
struct ToolCallThenOverflowUntilMessageCountProducer {
    calls: Arc<std::sync::Mutex<usize>>,
    max_messages: usize,
    initial: MockApiClient,
    success: MockApiClient,
}

impl MockStreamProducer for ToolCallThenOverflowUntilMessageCountProducer {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        if *calls == 1 {
            return self.initial.create_mock_stream(messages);
        }
        if messages.len() > self.max_messages {
            return Err(anyhow::anyhow!(
                "request exceeds the available context size (8192 tokens)"
            ));
        }
        self.success.create_mock_stream(messages)
    }
}

#[derive(Clone)]
struct MultiRoundOverflowProducer {
    calls: Arc<std::sync::Mutex<usize>>,
}

impl MockStreamProducer for MultiRoundOverflowProducer {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        match *calls {
            1 => structured_tool_call_stream(messages, "file1.txt"),
            2 => overflow_error(),
            3 => structured_tool_call_stream(messages, "file2.txt"),
            4 => overflow_error(),
            5 => structured_tool_call_stream(messages, "file3.txt"),
            6 => overflow_error(),
            7 => structured_tool_call_stream(messages, "file4.txt"),
            8 => overflow_error(),
            9 => text_response_stream(messages, "done"),
            _ => unreachable!("unexpected create_stream call count"),
        }
    }
}

fn structured_tool_call_response(path: &str) -> Vec<String> {
    vec![
        r#"event: message_start
data: {"type": "message_start", "message": {"id": "msg_mock_history_01", "type": "message", "role": "assistant", "model": "mock-model", "content": [], "stop_reason": null, "stop_sequence": null, "usage": {"input_tokens": 10, "output_tokens": 1}}}"#
            .to_string(),
        r#"event: content_block_start
data: {"type": "content_block_start", "index":0,"content_block":{"type":"tool_use","id":"toolu_mock_history_01", "name":"read_file","input":{}}}"#
            .to_string(),
        format!(
            r#"event: content_block_delta
data: {{"type": "content_block_delta", "index":0,"delta":{{"type":"input_json_delta","partial_json":"{{\"path\": \"{path}\"}}"}}}}"#
        ),
        r#"event: content_block_stop
data: {"type": "content_block_stop", "index":0}"#
            .to_string(),
        r#"event: message_delta
data: {"type": "message_delta", "delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":6}}"#
            .to_string(),
        r#"event: message_stop
data: {"type": "message_stop"}"#
            .to_string(),
    ]
}

fn structured_tool_call_stream(
    messages: &[ApiMessage],
    path: &str,
) -> anyhow::Result<SignalStream> {
    MockApiClient::new(vec![structured_tool_call_response(path)]).create_mock_stream(messages)
}

fn text_response_stream(messages: &[ApiMessage], text: &str) -> anyhow::Result<SignalStream> {
    MockApiClient::new(vec![vec![format!(
        r#"data: {{"choices":[{{"delta":{{"content":"{text}"}},"finish_reason":"stop"}}]}}"#
    )]])
    .create_mock_stream(messages)
}

fn overflow_error() -> anyhow::Result<SignalStream> {
    Err(anyhow::anyhow!(
        "request exceeds the available context size (8192 tokens)"
    ))
}

#[test]
fn format_tool_result_tracks_read_diff_and_repeat_cycle() {
    let mut manager = ConversationManager::new_mock(
        ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
            vec![],
        ))),
        HashMap::new(),
    );
    let input = serde_json::json!({ "path": "cal.rs" });
    let first = manager.format_tool_result_for_history(
        "read_file",
        &input,
        &Ok("line1\nline2".to_string()),
        true,
    );
    assert!(first.contains("Content for model context:") && first.contains("line1"));

    let second = manager.format_tool_result_for_history(
        "read_file",
        &input,
        &Ok("line1\nline2".to_string()),
        true,
    );
    assert!(second.contains("No changes since last read"));

    let third = manager.format_tool_result_for_history(
        "read_file",
        &input,
        &Ok("line1\nchanged".to_string()),
        true,
    );
    assert!(third.contains("content changed") && third.contains("line1\nchanged"));
}

#[test]
fn text_protocol_tool_results_count_as_tool_result_messages() {
    let message = ApiMessage {
        role: "user".to_string(),
        content: Content::Text(
            "tool_result read_file:\nRead foo.rs: 10 chars, 2 lines.".to_string(),
        ),
        cache_hint: None,
    };

    assert!(message_contains_tool_result(&message));
}

#[test]
fn clear_messages_resets_cached_conversation_state() {
    let client = ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
        vec![],
    )));
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    manager.push_user_message("hello".to_string(), None);
    manager.ensure_task_doc();
    manager.begin_turn_doc("hello".to_string(), PulseToolPolicy::Default);
    manager.clear_messages();
    assert!(manager.messages_for_api().is_empty());
    assert!(manager.task_doc.is_none());
}

#[tokio::test]
async fn send_message_applies_shared_prefix_cache_hint_to_user_turn() {
    let shared_prefix_context =
        "## Shared context prefix\n### File rollups\n- src/lib.rs\n```text\npub fn run() {}\n```\n";
    let client = ApiClient::new_mock(Arc::new(crate::api::mock_client::MockApiClient::new(
        vec![],
    )));
    client.set_supplementary_system_prompt(Some("Respond as a focused Rust reviewer.".to_string()));
    let expected_hint = client
        .shared_prefix_fingerprint(shared_prefix_context)
        .expect("shared prefix fingerprint");
    let mut manager = ConversationManager::new_mock(client, HashMap::new());

    let response = manager
        .send_message_with_policy(
            "what git tools are available?".to_string(),
            None,
            PulseToolPolicy::Default,
            Some(shared_prefix_context.to_string()),
        )
        .await
        .expect("send_message_with_policy");

    assert!(response.contains("git_status"));
    assert_eq!(manager.api_messages[0].role, "user");
    assert_eq!(
        manager.api_messages[0].cache_hint.as_deref(),
        Some(expected_hint.as_str())
    );
}

#[test]
fn a_text_that_is_cut_twice_tells_the_whole_loss() {
    let text = "\u{e9}".repeat(20_000);
    let once = truncate_for_history(&text, 2_500);
    for cut in [truncate_for_history(&once, 1_200), once] {
        let kept = cut.matches('\u{e9}').count();
        let told = format!("\n...[{} chars omitted]...\n", 20_000 - kept);
        assert!(cut.contains(&told), "{kept} are left");
    }
}

#[test]
fn truncate_for_history_preserves_head_and_suffix_context() {
    let long = "head-aaaa-bbbb-cccc-dddd-eeee-ffff-gggg-suffix";
    let shortened = truncate_for_history(long, 40);
    assert!(
        shortened.contains("chars omitted")
            && shortened.contains("head")
            && shortened.contains("suffix")
    );

    let short = "abcdefghij";
    assert_eq!(truncate_for_history(short, 40), short);
}

/// " M part1.txt" was taken for a file that is ready for the commit. The line is not part of the
/// output, and the long form says it in its own words.
#[test]
fn a_short_git_status_says_which_letters_are_staged() {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    let mut told = |input: serde_json::Value, output: &str| {
        manager.format_tool_result_for_history("git_status", &input, &Ok(output.into()), true)
    };
    let line = "\"M \" is staged, \" M\" is changed but not staged";
    let short = told(serde_json::json!({}), " M a\nM  b");
    assert!(short.contains(line), "{short}");
    assert!(short.ends_with("\nOutput:\n M a\nM  b"), "{short}");
    assert!(!told(serde_json::json!({ "short": false }), "On branch main\n").contains(line));
    assert!(!told(serde_json::json!({}), "No changes.").contains(line));
}
