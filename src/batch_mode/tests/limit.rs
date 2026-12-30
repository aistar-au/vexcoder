use super::*;
use crate::local_api::{LocalApiMode, LocalApiTaskShared};
use crate::runtime::edit_loop::tests::{declared_rename, limited_edits};
use crate::runtime::json_handoff::{RuntimeEnvelope, RuntimeSignal};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn round_limit_preserves_the_last_failure() {
    let lock = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&lock, "VEX_MAX_TOOL_ROUNDS");
    lock.set_var("VEX_MAX_TOOL_ROUNDS", "2");
    let mut notices = Vec::new();
    for served in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let input = declared_rename(root);
        let replies = limited_edits();
        let manager = ConversationManager::new(
            crate::api::ApiClient::new_mock(replies.clone()),
            ToolOperator::new(root.into()),
        );
        let (tx, mut rx) = crate::runtime::inbox::channel();
        let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
        let mut config = Config::default_for_tui();
        config.working_dir = root.into();
        if served {
            let (frames, mut stream) = crate::runtime::delivery::channel();
            let shared =
                LocalApiTaskShared::new("limit".into(), frames, Default::default(), 1_000_000);
            let mut mode = LocalApiMode::new(Arc::new(Mutex::new(shared)))
                .for_input(&config, "limit", &input)
                .unwrap();
            mode.on_user_input(input, &mut ctx);
            while mode.is_pulse_in_progress() {
                match rx.recv().await.unwrap() {
                    UiUpdate::ToolApprovalRequest(req) => req.response_tx.send(true).unwrap(),
                    update => mode.on_model_update(update, &mut ctx),
                }
            }
            let mut signals = Vec::new();
            while let Ok(frame) = stream.try_recv() {
                let frame: RuntimeEnvelope = serde_json::from_str(&frame).unwrap();
                signals.push(frame.signal);
            }
            assert!(
                matches!(signals.pop(), Some(RuntimeSignal::PulseEnd { status, .. }) if status == "failed")
            );
            assert!(matches!(
                signals.pop(),
                Some(RuntimeSignal::MaxTurnsReached { max_turns: 2 })
            ));
            notices.push(
                signals
                    .iter()
                    .filter_map(|signal| match signal {
                        RuntimeSignal::TranscriptLine { line } => Some(line.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        } else {
            let mut mode = BatchMode::new(
                "limit".into(),
                BatchRunOpts {
                    auto_approve: Some(AutoApproveScope::Task),
                    ..Default::default()
                },
                None,
                None,
            )
            .configured(&config, Default::default());
            mode.on_user_input(input, &mut ctx);
            while !mode.is_done() {
                mode.on_model_update(rx.recv().await.unwrap(), &mut ctx);
            }
            assert_eq!(mode.status(), &TaskStatus::MaxTurnsReached);
            notices.push(mode.output_lines().join("\n"));
        }
        assert_eq!(replies.requests.lock().unwrap().len(), 5);
        assert!(!root.join("checks").exists());
    }
    for notice in &notices {
        assert!(
            notice.contains("Tool round limit reached (2). Rename `a` to `b` at a.rs:1."),
            "{notices:?}"
        );
    }
}

#[tokio::test]
async fn round_limit_refuses_a_final_write_before_dispatch() {
    use crate::runtime::edit_loop::tests::readback::{call, patch};
    let _lock = crate::test_support::ENV_LOCK.lock().await;
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let input = declared_rename(root);
    let before = std::fs::read(root.join("a.rs")).unwrap();
    let mut rounds: Vec<_> = (1..=12)
        .map(|offset| {
            call(
                &format!("read-{offset}"),
                "read_file",
                serde_json::json!({"path":"a.rs","offset":offset}),
            )
        })
        .collect();
    rounds.push(patch("late", "fn f(){let b=0;use_it(b);}\n"));
    let replies = Arc::new(crate::api::mock_client::MockApiClient::new(rounds));
    let manager = ConversationManager::new(
        crate::api::ApiClient::new_mock(replies.clone()),
        ToolOperator::new(root.into()),
    );
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    let mut mode = BatchMode::new(
        "limit".into(),
        BatchRunOpts {
            auto_approve: Some(AutoApproveScope::Task),
            ..Default::default()
        },
        None,
        None,
    )
    .configured(&config, Default::default());
    mode.on_user_input(input, &mut ctx);
    while !mode.is_done() {
        mode.on_model_update(rx.recv().await.unwrap(), &mut ctx);
    }
    assert_eq!(std::fs::read(root.join("a.rs")).unwrap(), before);
    assert_eq!(mode.status(), &TaskStatus::MaxTurnsReached);
    assert!(
        mode.output_lines()
            .join("\n")
            .contains("Tool round limit reached (12).")
    );
    assert_eq!(replies.remaining(), 0);
    assert!(!root.join("checks").exists());
}
