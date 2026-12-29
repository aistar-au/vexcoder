use super::*;

#[tokio::test]
async fn batch_mode_does_not_complete_on_silence() {
    let result = run_batch_mode("echo hello", 3).await.unwrap();
    assert_ne!(result.status, TaskStatus::Completed);
}

#[test]
fn batch_mode_ignores_non_task_ui_updates() {
    use crate::api::mock_client::MockApiClient;
    use std::collections::HashMap;
    use std::sync::Arc;

    let mut mode = BatchMode::new("task".to_string(), BatchRunOpts::default(), None, None);
    let client = crate::api::ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let conversation = crate::state::ConversationManager::new_mock(client, HashMap::new());
    let (tx, _rx) = mpsc::unbounded_channel::<UiUpdate>();
    let mut ctx = RuntimeContext::new(conversation, tx, CancellationToken::new());

    mode.on_model_update(UiUpdate::TranscriptLine("noise".to_string()), &mut ctx);
    mode.on_model_update(
        UiUpdate::EditLoopComplete {
            outcome: EditLoopOutcome::Cancelled,
            last_validation_result: None,
        },
        &mut ctx,
    );

    assert!(mode.current_response.is_empty());
    assert!(mode.output_lines.is_empty());
    assert_eq!(mode.status, TaskStatus::Ready);
}

#[tokio::test]
async fn batch_mode_memory_clear_requires_auto_approve() {
    let result = run_batch_mode_with_opts(
        "/memory clear",
        BatchRunOpts {
            format: OutputFormat::Text,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(result.status, TaskStatus::Failed);
    assert!(
        result
            .output_lines
            .iter()
            .any(|line| line.contains("requires --auto-approve")),
    );
}

#[tokio::test]
async fn batch_mode_jsonl_output_has_required_fields() {
    let output = capture_batch_jsonl("echo hello", 3).await.unwrap();
    let records: Vec<serde_json::Value> = output
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();

    let pulse = records
        .iter()
        .find(|r| !r["summary"].as_bool().unwrap_or(false))
        .expect("pulse record");
    assert_eq!(pulse["pulse"], 1);
    assert!(pulse["changed_files"].is_array());

    let summary = records
        .iter()
        .find(|r| r["summary"].as_bool() == Some(true))
        .expect("summary record");
    assert_ne!(summary["status"], "Completed");
}

#[tokio::test]
async fn batch_mode_zero_max_turns_produces_max_turns_reached() {
    let result = run_batch_mode_with_opts(
        "task",
        BatchRunOpts {
            max_turns: Some(0),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(result.status, TaskStatus::MaxTurnsReached);
}

#[tokio::test]
async fn empty_stop_needs_a_verdict() {
    use crate::api::{ApiClient, mock_client::MockApiClient};
    let workspace = tempfile::tempdir().unwrap();
    let notes = workspace.path().join("notes.md");
    let mut statuses = vec![];
    for reply in ["", "DONE", "local"] {
        let script = vec![
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.into(),
            format!(r#"data: {{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"{reply}"}}}}"#),
            r#"data: {"type":"message_stop"}"#.into(),
        ];
        let client = ApiClient::new_mock(std::sync::Arc::new(MockApiClient::new(vec![script])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(workspace.path().into()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, tx, CancellationToken::new());
        let mut mode = BatchMode::new(
            "test".into(),
            BatchRunOpts {
                max_turns: Some(1),
                auto_approve: Some(AutoApproveScope::Task),
                ..Default::default()
            },
            Some(notes.clone()),
            None,
        );
        if reply == "local" {
            std::fs::write(&notes, "temporary").unwrap();
            mode.on_user_input("/memory clear".into(), &mut ctx);
            assert!(mode.is_done());
            assert!(!notes.exists() || std::fs::read_to_string(&notes).unwrap().is_empty());
        } else {
            mode.on_user_input("Rename old to new".into(), &mut ctx);
            while !mode.is_done() {
                mode.on_model_update(rx.recv().await.unwrap(), &mut ctx);
            }
            let pulse: serde_json::Value = serde_json::from_str(&mode.output_lines()[0]).unwrap();
            let limit = "Edit attempt limit reached (1). No workspace changes recorded. Task remains incomplete.";
            assert_eq!(pulse["response"], format!("{reply}\n{limit}").trim_start());
        }
        statuses.push(mode.status().clone());
    }
    assert_eq!(
        statuses,
        [
            TaskStatus::MaxTurnsReached,
            TaskStatus::MaxTurnsReached,
            TaskStatus::Completed
        ]
    );
}

#[test]
fn v1_reader_loses_verification_not_run_in_batch_summary() {
    use crate::runtime::json_handoff::{
        PulseEndContext, RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal,
        derive_batch_records,
    };
    let read = |code: &str| {
        let mut writer = RuntimeEnvelopeNormalizer::new("reader");
        let mut frames = vec![writer.start_pulse(1, Some("check".into())).unwrap()];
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
        let wire = serde_json::to_vec(&frames).unwrap();
        let decoded: Vec<RuntimeEnvelope> = serde_json::from_slice(&wire).unwrap();
        assert!(
            matches!(&decoded[1].signal, RuntimeSignal::Error { code: actual, recoverable: false, .. } if actual == code)
        );
        assert!(
            matches!(&decoded[2].signal, RuntimeSignal::PulseEnd { status, .. } if status == "failed")
        );
        derive_batch_records(&decoded, None)
    };
    let skipped = read("verification_not_run");
    let failed = read("validation_failed");
    assert_eq!(skipped.summary.as_ref().unwrap().status, "failed");
    assert_eq!(skipped, failed);
}

#[cfg(unix)]
#[tokio::test]
async fn batch_stops_after_declared_edits() {
    use crate::runtime::edit_loop::tests::{declared_rename, queued_edits};
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    let replies = queued_edits();
    let client = crate::api::ApiClient::new_mock(replies.clone());
    let conversation = ConversationManager::new(client, ToolOperator::new(root.into()));
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut ctx = RuntimeContext::new(conversation, tx, CancellationToken::new());
    let mut mode = BatchMode::new(
        "batch".into(),
        BatchRunOpts {
            max_turns: Some(1),
            auto_approve: Some(AutoApproveScope::Task),
            ..Default::default()
        },
        None,
        None,
    );
    mode.edit_loop = mode.edit_loop.with_working_dir(root.into());
    mode.on_user_input(input, &mut ctx);
    while !mode.is_done() {
        mode.on_model_update(rx.recv().await.unwrap(), &mut ctx);
    }
    let requests = replies.requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "extra request after exact edit");
    assert_eq!(
        serde_json::to_value(requests[0].last().unwrap()).unwrap()["content"],
        "Rename a to b in a.rs."
    );
    assert!(
        !serde_json::to_string(&*requests)
            .unwrap()
            .contains("[task]")
    );
    assert_eq!(mode.status(), &TaskStatus::Completed);
    assert!(mode.output_lines()[0].contains("Validation passed. Exit 0."));
    assert_eq!(
        std::fs::read_to_string(root.join("checks")).unwrap(),
        "checked\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn f(){let b=0;use_it(b);}\n"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn read_only_question_finishes_without_validation() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\n",
    )
    .unwrap();
    std::fs::create_dir(root.join(".vex")).unwrap();
    std::fs::write(
        root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='check'\nprogram='sh'\nargs=['-c','touch ran']\n",
    )
    .unwrap();
    for format in [OutputFormat::Text, OutputFormat::Jsonl] {
        let reply=vec![
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.into(),
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Answer."}}"#.into(),
            r#"data: {"type":"message_stop"}"#.into()
        ];
        let script = crate::api::mock_client::MockApiClient::new(vec![reply, vec![]]);
        let client = crate::api::ApiClient::new_mock(std::sync::Arc::new(script.clone()));
        let conversation = ConversationManager::new(client, ToolOperator::new(root.into()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, tx, CancellationToken::new());
        let mut mode = BatchMode::new(
            "question".into(),
            BatchRunOpts {
                format,
                ..Default::default()
            },
            None,
            None,
        );
        mode.edit_loop = mode.edit_loop.with_working_dir(root.into());
        mode.on_user_input(
            "[task]\nintent='read_only'\ninstruction='What does this project do?'".into(),
            &mut ctx,
        );
        while !mode.is_done() {
            mode.on_model_update(rx.recv().await.unwrap(), &mut ctx);
        }
        assert_eq!(script.remaining(), 1);
        assert!(!root.join("ran").exists());
        assert_eq!(
            crate::exec::exit_code_for_status(mode.status().clone()),
            std::process::ExitCode::from(3)
        );
        assert_eq!(mode.status().to_string(), "finished_unverified");
        let text = mode.output_lines().join("\n");
        assert!(
            text.contains("Answer.")
                && text.contains("Finished without verification. No validation commands ran."),
            "{text}"
        );
        if format == OutputFormat::Jsonl {
            let summary: serde_json::Value =
                serde_json::from_str(mode.output_lines().last().unwrap()).unwrap();
            assert_eq!(summary["status"], "FinishedUnverified");
            let restored: TaskStatus = serde_json::from_value(summary["status"].clone()).unwrap();
            assert_eq!(&restored, mode.status());
        }
    }
}

#[cfg(unix)]
mod limit;
