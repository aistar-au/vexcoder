//! A pulse with one file call, and the checks of everything that reads it.

use super::*;
use crate::runtime::json_handoff::RuntimeEnvelopeNormalizer;
use crate::runtime::{PulseEntry, RuntimeSignal, TaskDocumentCondenser};
use crate::state::{StreamBlock, ToolStatus};
use crate::types::{Content, ContentBlock};
use futures::StreamExt;
use std::collections::BTreeSet;
use tokio::sync::oneshot;

type Requests = Arc<Mutex<Vec<Vec<ApiMessage>>>>;

/// Sends one reply for each request and keeps what the model is told.
struct Model {
    replies: MockApiClient,
    requests: Requests,
    cancel: Option<(CancellationToken, By)>,
}

/// What cancels the pulse, inside the worker's own step.
#[derive(Clone, Copy)]
pub(super) enum By {
    /// The second request, whose reply then stays open.
    SecondRequest,
    /// The end of the second reply, which is the answer of the pulse.
    EndOfAnswer,
}

impl MockStreamProducer for Model {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut requests = self.requests.lock().unwrap();
        requests.push(messages.to_vec());
        match &self.cancel {
            Some((cancel, By::SecondRequest)) if requests.len() == 2 => {
                cancel.cancel();
                let reply = self.replies.create_mock_stream(messages)?;
                let open = reply.take(OPEN_REPLY).chain(futures::stream::pending());
                Ok(Box::pin(open))
            }
            Some((cancel, By::EndOfAnswer)) if requests.len() == 2 => {
                CancelAtEof(cancel.clone(), self.replies.clone()).create_mock_stream(messages)
            }
            _ => self.replies.create_mock_stream(messages),
        }
    }
}

/// Events of the reply that stays open. The supervisor picks at random between a cancel and a
/// waiting update, so by chance alone it passes all of these on once in 2^40 pulses.
const OPEN_REPLY: usize = 40;

/// A pulse whose model writes one file, and a client that follows it.
pub(super) struct Followed {
    pub(super) ctx: RuntimeContext,
    updates: crate::runtime::inbox::Receiver,
    requests: Requests,
    workspace: tempfile::TempDir,
    normalizer: RuntimeEnvelopeNormalizer,
    events: Vec<RuntimeSignal>,
    /// Cancelled once the model has cancelled the pulse.
    cancelled_by_model: Option<CancellationToken>,
}

impl Followed {
    pub(super) fn start(protocol: ModelProtocol, by: Option<By>) -> Self {
        let cancel = CancellationToken::new();
        let write = json!({"path":"result.txt","content":"first write"});
        let word = |n| json!({"choices":[{"index":0,"delta":{"content":format!("word {n} ")}}]});
        let second = match by {
            Some(By::SecondRequest) => events(&(0..2 * OPEN_REPLY).map(word).collect::<Vec<_>>()),
            _ => answer(protocol),
        };
        let first = tool_round(protocol, &[("write_file", write)]);
        let requests = Requests::default();
        let client = ApiClient::new_mock(Arc::new(Model {
            replies: MockApiClient::new([first, second, answer(protocol)].map(|r| vec![r]).into()),
            requests: Arc::clone(&requests),
            cancel: by.map(|by| (cancel.clone(), by)),
        }));
        let workspace = tempfile::tempdir().unwrap();
        let operator = ToolOperator::new(workspace.path().to_path_buf());
        let manager = ConversationManager::new(client, operator);
        let (tx, updates) = crate::runtime::inbox::channel();
        let mut ctx = RuntimeContext::new(manager, tx, cancel.clone());
        ctx.start_pulse("first question".into());
        Self {
            ctx,
            updates,
            requests,
            workspace,
            normalizer: {
                let mut writer = RuntimeEnvelopeNormalizer::new("task");
                writer.start_pulse(1, None).unwrap();
                writer
            },
            events: Vec::new(),
            cancelled_by_model: by.map(|_| cancel),
        }
    }

    fn follow(&mut self, update: UiUpdate) -> Option<oneshot::Sender<bool>> {
        if let UiUpdate::ToolApprovalRequest(request) = update {
            return Some(request.response_tx);
        }
        let envelopes = self.normalizer.publish_update(update).unwrap();
        self.events.extend(envelopes.into_iter().map(|e| e.signal));
        None
    }

    pub(super) async fn next(&mut self) -> Option<oneshot::Sender<bool>> {
        let update = tokio::time::timeout(Duration::from_secs(10), self.updates.recv());
        let update = update.await.expect("the pulse hangs").unwrap();
        self.follow(update)
    }

    /// Lets every task run until it waits, then reads what they sent. The count only has to
    /// exceed the steps between a cancel and an end.
    pub(super) async fn settle(&mut self) {
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        while let Ok(update) = self.updates.try_recv() {
            self.follow(update);
        }
    }

    pub(super) async fn approval(&mut self) -> oneshot::Sender<bool> {
        loop {
            if let Some(response) = self.next().await {
                return response;
            }
        }
    }

    pub(super) fn executing(&self) -> bool {
        self.events.iter().any(|event| {
            matches!(
                event,
                RuntimeSignal::ToolCallStatusUpdated {
                    status: ToolStatus::Executing,
                    ..
                }
            )
        })
    }

    pub(super) fn file(&self) -> Option<String> {
        std::fs::read_to_string(self.workspace.path().join("result.txt")).ok()
    }

    pub(super) fn ends(&self) -> Vec<&str> {
        self.events
            .iter()
            .filter_map(|event| match event {
                RuntimeSignal::PulseEnd { status, .. } => Some(status.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Waits for the end, for the file tools and for what they may still send.
    pub(super) async fn end(&mut self) {
        while self.ends().is_empty() {
            self.next().await;
        }
        let cancel = self.cancelled_by_model.as_ref();
        assert!(cancel.is_none_or(|c| c.is_cancelled()), "no cancel came");
        self.ctx.cancel_pulse();
        tokio::task::spawn_blocking(|| ()).await.unwrap();
        self.settle().await;
        assert_eq!(self.ends().len(), 1);
        let last = self.events.last().unwrap();
        assert!(matches!(last, RuntimeSignal::PulseEnd { .. }), "{last:?}");
    }

    /// `requests` is how often the pulse asks the model, `ran` how the call ended and `told` how
    /// the result starts that the model gets in the next pulse.
    pub(super) async fn check(
        mut self,
        outcome: PulseOutcome,
        requests: usize,
        ran: ToolStatus,
        told: &str,
    ) {
        self.end().await;
        let written = ran == ToolStatus::Complete;
        assert_eq!(self.file().as_deref(), written.then_some("first write"));
        assert_eq!(self.requests.lock().unwrap().len(), requests);

        let mut doc = self
            .ctx
            .conversation
            .lock()
            .await
            .task_doc()
            .unwrap()
            .clone();
        let turn = doc.completed_turns.pop().unwrap();
        assert!(doc.completed_turns.is_empty() && doc.active_pulse.is_none());
        assert_eq!(turn.outcome, outcome);
        let (calls, text) = calls_and_text(turn.entries);
        let condenser = TaskDocumentCondenser::new();
        condenser.begin_turn(&mut doc, String::new(), 0, Default::default());
        let mut open = BTreeSet::new();
        for event in std::mem::take(&mut self.events) {
            match &event {
                RuntimeSignal::TranscriptBlockStart {
                    index,
                    block: StreamBlock::Thinking { .. } | StreamBlock::FinalText { .. },
                } => open.insert(*index),
                RuntimeSignal::TranscriptBlockComplete { index } => open.remove(index),
                _ => false,
            };
            condenser.apply_runtime_signal(&mut doc, event);
        }
        let client = calls_and_text(doc.active_pulse.unwrap().entries);
        let [PulseEntry::ToolCall { id, status, .. }, results @ ..] = &calls[..] else {
            panic!("{calls:?}");
        };
        // A client gets the result of a failed call a second time, as text of the model.
        let copy = match results {
            [PulseEntry::ToolResult { output, .. }] if ran == ToolStatus::Error => output,
            _ => "",
        };
        assert_eq!(client, (calls.clone(), format!("{copy}{text}")));
        assert_eq!(*status, ran);
        // The status alone is enough for a call that the cancel stopped.
        assert!(
            results.len() == 1 || ran == ToolStatus::Cancelled,
            "{calls:?}"
        );
        for result in results {
            let right = matches!(result, PulseEntry::ToolResult { tool_call_id, output, is_error, .. }
                if tool_call_id == id && output.starts_with(told) && *is_error != written);
            assert!(right, "{calls:?}");
        }
        assert!(open.is_empty(), "open blocks: {open:?}");

        self.normalizer.start_pulse(2, None).unwrap();
        self.ctx.start_pulse("second question".into());
        while self.ends().is_empty() {
            self.next().await;
        }
        let asked = self.requests.lock().unwrap();
        assert_eq!(asked.len(), requests + 1);
        let blocks = asked[requests]
            .iter()
            .filter_map(|message| match &message.content {
                Content::Blocks(blocks) => Some(blocks),
                Content::Text(_) => None,
            });
        let blocks: Vec<_> = blocks.flatten().collect();
        // P03 keeps a completed answer in a structured text block as well.
        // An interrupted answer must leave just the call and its result.
        let blocks = if outcome == PulseOutcome::Completed {
            let (last, calls) = blocks.split_last().unwrap();
            assert!(matches!(last, ContentBlock::Text { text, citations: None } if text == "ok"));
            calls
        } else {
            blocks.as_slice()
        };
        let [
            ContentBlock::ToolUse { id: call, .. },
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            },
        ] = blocks
        else {
            panic!("{blocks:?}");
        };
        assert_eq!(id, "tx_1_0001");
        assert_eq!([call.as_str(), tool_use_id.as_str()], ["call_0", "call_0"]);
        assert!(
            content.starts_with(told) && *is_error != written,
            "{content}"
        );
    }
}

/// The calls with their results, and the text. Each document numbers its steps itself.
fn calls_and_text(mut entries: Vec<PulseEntry>) -> (Vec<PulseEntry>, String) {
    let mut text = String::new();
    entries.retain_mut(|entry| match entry {
        PulseEntry::ToolCall { step_id, .. } | PulseEntry::ToolResult { step_id, .. } => {
            *step_id = 0;
            true
        }
        PulseEntry::AssistantBlock { block, .. } => {
            text.push_str(&block.content);
            false
        }
        _ => false,
    });
    (entries, text)
}
