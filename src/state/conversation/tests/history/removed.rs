//! The event for removed history: both places that remove some, and none when nothing is removed.
use super::*;

#[tokio::test]
async fn private_removal_counts_leave_v1_unchanged() -> Result<()> {
    for (earlier, compaction, counts) in [
        (12, false, (1, 0)),
        (1, true, (0, 1)),
        (0, false, (0, 0)),
        (1, false, (0, 0)),
        (0, true, (0, 0)),
    ] {
        let client = ApiClient::new_mock(Arc::new(CaptureMessagesThenSuccessProducer {
            calls: Arc::default(),
            seen: Arc::default(),
        }));
        let client = client.with_read_profile(crate::config::ReadProfile {
            targeted: true,
            ..Default::default()
        });
        client.set_server_info(crate::api::client::ServerInfo {
            n_ctx: 8_192,
            ..Default::default()
        });
        let config = crate::config::CompactionConfig {
            enabled: compaction,
            threshold_percent: 0,
            keep_recent_turns: 1,
            summary_max_tokens: 384,
        };
        let mut manager =
            ConversationManager::new_mock(client, HashMap::new()).with_compaction_config(config);
        let message = |role: &str, text: String| ApiMessage {
            role: role.to_string(),
            content: Content::Text(text),
            cache_hint: None,
        };
        for round in 0..earlier {
            let text = format!("secret {round} one two three four five six seven\n").repeat(100);
            manager.api_messages.push(message("user", text));
            manager
                .api_messages
                .push(message("assistant", "known".into()));
        }
        let (updates, mut seen) = tokio::sync::mpsc::unbounded_channel();
        manager.send_message("next".into(), Some(&updates)).await?;
        drop(updates);
        assert_eq!(
            (
                manager.prompt_log.window_cuts,
                manager.prompt_log.compactions
            ),
            counts
        );
        let mut writer = crate::runtime::json_handoff::RuntimeEnvelopeNormalizer::new("task");
        writer.start_pulse(1, None)?;
        let (tx, mut ui) = tokio::sync::mpsc::unbounded_channel();
        while let Some(update) = seen.recv().await {
            tx.send(crate::runtime::context::screen_update(update))
                .unwrap();
        }
        drop(tx);
        let mut seq = 1;
        while let Some(update) = ui.recv().await {
            for frame in writer.publish_update(update)? {
                seq += 1;
                assert_eq!(frame.seq, seq);
                assert_ne!(
                    serde_json::to_value(&frame.signal)?["type"],
                    "history_removed"
                );
            }
        }
        assert!(seq > 1);
    }
    Ok(())
}
