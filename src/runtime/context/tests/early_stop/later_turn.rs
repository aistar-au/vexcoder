use super::*;
use crate::state::StreamBlock;
use crate::test_support::{ENV_LOCK, EnvRestore};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Replies {
    rounds: MockApiClient,
    silent: bool,
    calls: AtomicUsize,
    waiting: tokio::sync::Notify,
}

impl MockStreamProducer for Replies {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 1 {
            self.waiting.notify_one();
            if self.silent {
                return Ok(Box::pin(futures::stream::pending()));
            }
        }
        self.rounds.create_mock_stream(messages)
    }
}

async fn later_turn(silent: bool) {
    let lock = ENV_LOCK.lock().await;
    let _restore = EnvRestore::capture(&lock, "VEX_TOOL_TIMEOUT_SECS");
    lock.set_var("VEX_TOOL_TIMEOUT_SECS", "2");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("late");
    let mut operator = ToolOperator::new(dir.path().into());
    let (release, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(resume);
    operator.after_claim = Some(Arc::new(move || {
        let _ = resume.lock().unwrap().recv_timeout(Duration::from_secs(20));
    }));
    let protocol = ModelProtocol::ChatCompat;
    let replies = Arc::new(Replies {
        rounds: MockApiClient::new(vec![
            vec![tool_round(
                protocol,
                &[("write_file", json!({"path":"late","content":"written"}))],
            )],
            vec![tool_round(
                protocol,
                &[("read_file", json!({"path":"late"}))],
            )],
        ]),
        silent,
        calls: AtomicUsize::new(0),
        waiting: Default::default(),
    });
    let manager = ConversationManager::new(ApiClient::new_mock(replies.clone()), operator);
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    ctx.start_pulse("write".into());
    tokio::time::timeout(Duration::from_secs(9), async {
        let mut reported = false;
        loop {
            match rx.recv().await.unwrap() {
                UiUpdate::ToolApprovalRequest(req) => req.response_tx.send(true).unwrap(),
                UiUpdate::StreamBlockStart {
                    block:
                        StreamBlock::ToolResult {
                            output, is_error, ..
                        },
                    ..
                } => {
                    assert!(is_error && output.contains("unknown"), "{output}");
                    reported = true;
                }
                UiUpdate::Error(message) => {
                    assert!(reported && message.contains("unknown"), "{message}");
                    break;
                }
                UiUpdate::PulseComplete => panic!("unexpected completion"),
                _ => {}
            }
        }
    })
    .await
    .expect("first write result");
    ctx.start_pulse("read".into());
    tokio::time::timeout(Duration::from_secs(2), async {
        replies.waiting.notified().await;
        if !silent {
            while !matches!(
                rx.recv().await.unwrap(),
                UiUpdate::StreamBlockStart {
                    block: StreamBlock::ToolCall { .. },
                    ..
                }
            ) {}
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("second turn started");
    ctx.cancel_pulse();
    let ended = tokio::time::timeout(Duration::from_millis(4250), async {
        loop {
            match rx.recv().await.unwrap() {
                UiUpdate::PulseCancelled => break,
                UiUpdate::PulseComplete | UiUpdate::Error(_) => panic!("expected cancellation"),
                _ => {}
            }
        }
    })
    .await;
    assert!(!out.exists());
    release.send(()).unwrap();
    ended.expect("cancel waited for the earlier write");
    tokio::time::timeout(Duration::from_secs(3), async {
        while std::fs::read_to_string(&out).as_deref().ok() != Some("written") {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(replies.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn cancel_during_read_queued_behind_an_earlier_write() {
    later_turn(false).await;
}

#[tokio::test]
async fn cancel_before_reply_while_an_earlier_write_is_pending() {
    later_turn(true).await;
}
