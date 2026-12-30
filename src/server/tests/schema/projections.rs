use super::{Config, IntoResponse, to_bytes};
use crate::app::{TaskState, TuiMode, UiUpdate};
use crate::batch_mode::BatchMode;
use crate::runtime::json_handoff::{
    PulseEndContext, RuntimeEnvelopeNormalizer as Writer, derive_batch_records,
};
use crate::state::StreamBlock;
use crate::test_support::{
    AcceptedFrame, EditLimit, EditLoopOutcome, RuntimeContext, RuntimeMode, TaskRun,
    ValidationResult,
};
use crate::test_support::{
    ModelBackendKind, Replay, RuntimeEnvelope, RuntimeSignal, TaskInfo, TaskStatus,
};
use serde_json::Value;
use std::sync::Arc;

#[test]
fn plan_07_three_views_promotes_provisional_text() {
    let mut w = Writer::new("promotion");
    let mut frames = vec![w.start_pulse(1, Some("first".into())).unwrap()];
    for signal in [
        RuntimeSignal::TranscriptBlockStart {
            index: 1,
            block: StreamBlock::Thinking {
                content: "".into(),
                collapsed: false,
            },
        },
        RuntimeSignal::TranscriptBlockDelta {
            index: 1,
            delta: "ok".into(),
        },
        RuntimeSignal::TranscriptBlockComplete { index: 1 },
        RuntimeSignal::TranscriptBlockPhaseUpdated {
            index: 1,
            phase: crate::runtime::AssistantPhase::Final,
            streaming: false,
        },
    ] {
        frames.push(w.emit_signal(signal).unwrap());
    }
    frames.extend(
        w.normalize_ui_update(&crate::runtime::UiUpdate::PulseComplete, None)
            .unwrap(),
    );
    let report = derive_batch_records(&frames, None);
    assert_eq!(report.pulses[0].response, "ok");
}

#[test]
fn recorded_error_codes_distinguish_unverified_work() {
    for (code, expected) in [
        ("verification_not_run", TaskStatus::FinishedUnverified),
        ("verification_failed", TaskStatus::Failed),
    ] {
        let mut writer = Writer::new("verdict");
        let mut frames = vec![writer.start_pulse(1, Some("task".into())).unwrap()];
        frames.extend(
            writer
                .emit_error(
                    code.into(),
                    "same notice".into(),
                    false,
                    PulseEndContext::default(),
                )
                .unwrap(),
        );
        let mut reader = Replay::new(TaskInfo::initial(
            "verdict".into(),
            String::new(),
            ModelBackendKind::LocalRuntime,
            0,
        ));
        for frame in &frames {
            reader.apply(frame).unwrap();
        }
        assert_eq!(reader.document().info.status, expected);
        assert_eq!(summary(&frames), expected.to_string());
    }
}

fn summary(frames: &[RuntimeEnvelope]) -> String {
    derive_batch_records(frames, None).summary.unwrap().status
}

pub(in crate::server::tests) async fn wire_copy(frames: &[Arc<AcceptedFrame>]) {
    let (mut tx, rx) = crate::local_api::delivery::channel();
    for frame in frames {
        tx.on_accepted(frame.clone());
    }
    drop(tx);
    let response = crate::server::sse::runtime_sse_response(rx, std::time::Duration::from_secs(5))
        .into_response();
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    let stream = std::str::from_utf8(&bytes).unwrap();
    let mut lines = stream
        .lines()
        .filter_map(|line| line.strip_prefix("data: "));
    for frame in frames {
        let json = lines.next().unwrap();
        assert_eq!(frame.json(), json);
        let row: Value = serde_json::from_str(json).unwrap();
        crate::wire::validate(&row).unwrap();
        let e = frame.envelope();
        assert!(
            stream
                .lines()
                .any(|l| l == format!("id: {}:{}", e.pulse, e.seq))
        );
    }
    assert_eq!(lines.next(), None);
}

#[tokio::test]
async fn plan_07_three_views() {
    exercise_views(
        EditLoopOutcome::Success {
            patch_applied: true,
            validate_passed: true,
        },
        TaskStatus::Completed,
    )
    .await;
}

#[tokio::test]
async fn one_verdict_across_surfaces() {
    use EditLoopOutcome::*;
    for (outcome, status) in [
        (
            Success {
                patch_applied: true,
                validate_passed: true,
            },
            TaskStatus::Completed,
        ),
        (FinishedUnverified, TaskStatus::FinishedUnverified),
        (
            RepeatedFailure {
                notice: "invalid bytes".into(),
            },
            TaskStatus::Failed,
        ),
        (ApprovalDenied, TaskStatus::Failed),
        (
            MaxTurnsReached {
                limit: EditLimit::Attempts(3),
                last_error: Some("first error".into()),
            },
            TaskStatus::MaxTurnsReached,
        ),
        (Cancelled, TaskStatus::Cancelled),
    ] {
        exercise_views(outcome, status).await;
    }
}

async fn exercise_views(outcome: EditLoopOutcome, status: TaskStatus) {
    use EditLoopOutcome::*;
    let mut run = TaskRun::local("verdict".into());
    run.begin(1, "edit".into()).unwrap();
    let validation = match &outcome {
        Success { .. } | RepeatedFailure { .. } => Some(ValidationResult {
            passed: status == TaskStatus::Completed,
            outputs: vec![],
        }),
        _ => None,
    };
    let tokens = crate::usage::PulseTokens {
        input: 8,
        output: 2,
        ..Default::default()
    };
    for (i, name) in ["git_status", "edit_file"].into_iter().enumerate() {
        let id = format!("provider-{i}");
        let call = StreamBlock::ToolCall {
            id: id.clone(),
            name: name.into(),
            input: serde_json::json!({"path":"a.rs"}),
            status: crate::state::ToolStatus::Pending,
        };
        let result = StreamBlock::ToolResult {
            tool_call_id: id,
            output: "recorded".into(),
            is_error: false,
            evidence: None,
        };
        for (j, block) in [call, result].into_iter().enumerate() {
            let index = i * 2 + j;
            run.ingest(UiUpdate::StreamBlockStart { index, block }, tokens)
                .unwrap();
            run.ingest(UiUpdate::StreamBlockComplete { index }, tokens)
                .unwrap();
        }
    }
    run.ingest(UiUpdate::StreamDelta("ok".into()), tokens)
        .unwrap();
    run.ingest(
        UiUpdate::EditLoopComplete {
            outcome,
            last_validation_result: validation.clone(),
        },
        tokens,
    )
    .unwrap();
    let frames = run.drain();
    let mut replay = Replay::new(TaskInfo::initial(
        "verdict".into(),
        String::new(),
        ModelBackendKind::LocalRuntime,
        0,
    ));
    let restored: Vec<_> = frames
        .iter()
        .map(|f| replay.apply(f.envelope()).unwrap().unwrap())
        .collect();
    assert_eq!(replay.document().info.status, status);
    assert!(
        replay
            .apply(frames.last().unwrap().envelope())
            .unwrap()
            .is_none()
    );
    let mut records = None;
    for pass in [frames, restored] {
        wire_copy(&pass).await;
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default_for_tui();
        config.working_dir = dir.path().into();
        let mut cli = TuiMode::new_with_config(None, config);
        let mut batch = BatchMode::new("verdict".into(), Default::default(), None, None);
        let client = crate::api::ApiClient::new_mock(Arc::new(
            crate::api::mock_client::MockApiClient::new(vec![]),
        ));
        let manager = crate::state::ConversationManager::new_mock(client, Default::default());
        let (tx, _rx) = crate::local_api::inbox::channel();
        let ctx = RuntimeContext::new(manager, tx, Default::default());
        for f in &pass {
            cli.on_accepted(f, &ctx);
            batch.on_accepted(f, &ctx);
        }
        let snapshot = TaskState::load(&TaskState::state_dir_from(dir.path()), "verdict").unwrap();
        assert_eq!(snapshot.status, status);
        assert_eq!(batch.status(), &status);
        let report = derive_batch_records(
            &pass
                .iter()
                .map(|f| f.envelope().clone())
                .collect::<Vec<_>>(),
            None,
        );
        assert_eq!(report.summary.unwrap().status, status.to_string());
        let turn = &report.pulses[0];
        assert_eq!(turn.tokens.input, 8);
        assert_eq!(turn.tokens.output, 2);
        assert_eq!(turn.changed_files, ["a.rs"]);
        assert_eq!(snapshot.changed_files, [std::path::PathBuf::from("a.rs")]);
        assert_eq!(turn.command_history.len(), 1);
        assert_eq!(snapshot.command_history, turn.command_history);
        assert_eq!(turn.command_history[0].program, "git status");
        assert!(turn.response.starts_with("ok"));
        assert!(cli.history_lines().iter().any(|l| l.contains("ok")));
        let line: Value = serde_json::from_str(&batch.output_lines()[0]).unwrap();
        assert_eq!(line, serde_json::to_value(turn).unwrap());
        assert_eq!(batch.output_lines().len(), 2);
        let actual = batch.output_lines().to_vec();
        assert_eq!(records.get_or_insert(actual.clone()), &actual);
        assert_eq!(
            pass.iter()
                .filter(|f| matches!(f.envelope().signal, RuntimeSignal::ValidationResult { .. }))
                .count(),
            usize::from(validation.is_some())
        );
    }
}
