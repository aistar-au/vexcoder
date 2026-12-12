use super::*;
use crate::runtime::json_handoff::{RuntimeEnvelopeNormalizer, derive_batch_records};
use crate::state::{StreamBlock, ToolStatus};
use serde_json::{Value, json};

#[tokio::test]
async fn headless_records_match_serialized_envelope_replay() {
    let client = crate::api::ApiClient::new_mock(std::sync::Arc::new(
        crate::api::mock_client::MockApiClient::new(vec![vec![]]),
    ));
    let conversation = ConversationManager::new_mock(client, Default::default());
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut ctx = RuntimeContext::new(conversation, tx, CancellationToken::new());
    let mut mode = BatchMode::new("task".into(), BatchRunOpts::default(), None, None);
    mode.on_user_input("review".into(), &mut ctx);
    let mut normalizer = RuntimeEnvelopeNormalizer::new("task");
    let mut frames = vec![normalizer.start_pulse(1, Some("review".into()))];
    for update in [
        UiUpdate::StreamBlockStart {
            index: 0,
            block: StreamBlock::Thinking {
                content: "internal".into(),
                collapsed: true,
            },
        },
        UiUpdate::StreamBlockDelta {
            index: 0,
            delta: " reasoning".into(),
        },
        UiUpdate::StreamBlockComplete { index: 0 },
        UiUpdate::StreamBlockStart {
            index: 1,
            block: StreamBlock::ToolCall {
                id: "a".into(),
                name: "git_status".into(),
                input: json!({}),
                status: ToolStatus::Executing,
            },
        },
        UiUpdate::StreamBlockStart {
            index: 2,
            block: StreamBlock::ToolResult {
                tool_call_id: "a".into(),
                output: "clean".into(),
                is_error: false,
                evidence: None,
            },
        },
        UiUpdate::StreamBlockStart {
            index: 3,
            block: StreamBlock::ToolCall {
                id: "b".into(),
                name: "write_file".into(),
                input: json!({"path":"a.txt"}),
                status: ToolStatus::Executing,
            },
        },
        UiUpdate::StreamBlockStart {
            index: 4,
            block: StreamBlock::ToolResult {
                tool_call_id: "b".into(),
                output: "ok".into(),
                is_error: false,
                evidence: None,
            },
        },
        UiUpdate::StreamDelta("done".into()),
        UiUpdate::PulseComplete,
    ] {
        frames.extend(normalizer.normalize_ui_update(&update, None));
        mode.on_model_update(update, &mut ctx);
    }
    let duplicate = frames
        .iter()
        .position(|f| {
            matches!(
                f.signal,
                crate::runtime::RuntimeSignal::ToolCallCompleted { .. }
            )
        })
        .unwrap();
    frames.insert(duplicate, frames[duplicate].clone());
    let wire = serde_json::to_vec(&frames).unwrap();
    let decoded: Vec<_> = serde_json::from_slice(&wire).unwrap();
    let replay = derive_batch_records(&decoded, None);
    let lines: Vec<Value> = mode
        .output_lines()
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["response"], "done");
    assert_eq!(lines[0]["changed_files"], json!(["a.txt"]));
    assert_eq!(lines[0]["command_history"].as_array().unwrap().len(), 1);
    assert_eq!(lines[1]["status"], "Completed");
    assert_eq!(lines[0], json!(replay.pulses[0]));
    assert_eq!(lines[1], json!(replay.summary.unwrap()));
}

#[test]
fn replay_preserves_headless_failure_and_limit_semantics() {
    let mut n = RuntimeEnvelopeNormalizer::new("task");
    let mut events = vec![n.start_pulse(1, Some("input".into()))];
    events.extend(n.normalize_ui_update(&UiUpdate::Error("offline".into()), None));
    let failed = derive_batch_records(&events, None);
    assert_eq!(failed.pulses[0].response, "offline");
    assert_eq!(failed.summary.unwrap().status, "Failed");
    let limited = derive_batch_records(&n.emit_max_turns_reached(1, Default::default()), None);
    assert!(limited.pulses.is_empty());
    assert_eq!(limited.summary.unwrap().status, "MaxTurnsReached");
    let mut events = vec![n.start_pulse(2, None)];
    events.extend(n.emit_cancelled(Default::default()));
    assert_eq!(
        derive_batch_records(&events, None).summary.unwrap().status,
        "Cancelled"
    );
}

#[test]
fn completed_provisional_text_requires_explicit_promotion() {
    let mut normalizer = RuntimeEnvelopeNormalizer::new("task");
    let mut frames = vec![normalizer.start_pulse(1, None)];
    for index in 0..3 {
        for update in [
            UiUpdate::StreamBlockStart {
                index,
                block: StreamBlock::Thinking {
                    content: format!("part{index}"),
                    collapsed: index == 2,
                },
            },
            UiUpdate::StreamBlockDelta {
                index,
                delta: "!".into(),
            },
            UiUpdate::StreamBlockComplete { index },
        ] {
            frames.extend(normalizer.normalize_ui_update(&update, None));
        }
    }
    for index in [1, 2] {
        frames.extend(normalizer.normalize_ui_update(
            &UiUpdate::StreamBlockStart {
                index,
                block: StreamBlock::FinalText {
                    content: String::new(),
                },
            },
            None,
        ));
    }
    frames.extend(normalizer.normalize_ui_update(&UiUpdate::PulseComplete, None));
    assert_eq!(
        derive_batch_records(&frames, None).pulses[0].response,
        "part1!"
    );
}
