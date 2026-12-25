//! The event for removed history: both places that remove some, and none when nothing is removed.
use super::*;
use crate::runtime::{HistoryRemovalReason, RuntimeSignal, UiUpdate};

/// Every signal of one more pulse after `earlier` exchanges, and the number of messages before it.
async fn signals(earlier: usize, compaction: bool) -> Result<(Vec<RuntimeSignal>, usize)> {
    let client = ApiClient::new_mock(Arc::new(CaptureMessagesThenSuccessProducer {
        calls: Arc::default(),
        seen: Arc::default(),
    }));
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
    let mut signals = Vec::new();
    while let Some(update) = seen.recv().await {
        if let UiUpdate::Signal(signal) = update {
            signals.push(*signal);
        }
    }
    Ok((signals, earlier * 2 + 1))
}

#[tokio::test]
async fn each_place_that_removes_history_says_so_once_before_the_answer() -> Result<()> {
    for (earlier, compaction, why) in [
        (12, false, HistoryRemovalReason::Window),
        (1, true, HistoryRemovalReason::Compaction),
    ] {
        let (signals, messages) = signals(earlier, compaction).await?;
        let is_event =
            |signal: &RuntimeSignal| matches!(signal, RuntimeSignal::HistoryRemoved { .. });
        assert_eq!(signals.iter().filter(|signal| is_event(signal)).count(), 1);
        let RuntimeSignal::HistoryRemoved {
            messages_before,
            messages_after,
            reason,
        } = signals[0]
        else {
            panic!("it is not the first signal: {signals:?}");
        };
        assert_eq!((messages_before, reason), (messages, why));
        assert!(messages_after < messages_before && messages_after > 0);
        let sent = serde_json::to_value(&signals[0])?;
        let expected = serde_json::json!({
            "type": "history_removed", "messages_before": messages_before,
            "messages_after": messages_after, "reason": why
        });
        assert_eq!(sent, expected, "numbers and a reason, and no text");
    }
    Ok(())
}

#[tokio::test]
async fn history_that_stays_is_no_event() -> Result<()> {
    for (earlier, compaction) in [(0, false), (1, false), (0, true)] {
        let (signals, _) = signals(earlier, compaction).await?;
        let sent = serde_json::to_string(&signals)?;
        assert!(
            !signals.is_empty() && !sent.contains("history_removed"),
            "{sent}"
        );
    }
    Ok(())
}
