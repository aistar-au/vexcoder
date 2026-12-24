#[cfg(test)]
use crate::api::ApiClient;
use crate::app::FacadeSessionTaskRollup;
use crate::config::Config;
use crate::runtime::UiUpdate;
use crate::runtime::context::RuntimeContext;
use crate::runtime::delta_accumulator::{DeltaAccumulator, PeerDelta};
use crate::runtime::frontend::{FrontendAdapter, InputOccurrence};
use crate::runtime::json_handoff::{
    RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal, approval_request_signal,
};
use crate::runtime::mode::RuntimeMode;
use crate::runtime::tokio::sync::{Mutex as AsyncMutex, broadcast, mpsc, oneshot};
#[cfg(test)]
use crate::state::ConversationManager;
use crate::state::PulseToolPolicy;
#[cfg(test)]
use crate::tools::ToolOperator;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const SESSION_TASK_EVENT_BUFFER: usize = 64;
const PEER_EVENT_BUFFER: usize = 128;
const RECENT_PEER_EVENT_LIMIT: usize = 128;

#[derive(Clone)]
pub(crate) struct LocalApiState {
    pub config: Config,
    pub tasks: Arc<AsyncMutex<HashMap<String, ActiveTask>>>,
    session_task_signals: broadcast::Sender<FacadeSessionTaskRollup>,
}

pub(crate) struct ActiveTask {
    pub interrupt_tx: mpsc::UnboundedSender<FrontendCommand>,
    pub shared: Arc<Mutex<LocalApiTaskShared>>,
}

pub(crate) struct LocalApiTaskShared {
    pub normalizer: RuntimeEnvelopeNormalizer,
    pub envelope_tx: mpsc::UnboundedSender<String>,
    pub peer_update_rx: mpsc::Receiver<PeerDelta>,
    pub recent_peer_updates: VecDeque<PeerDelta>,
    /// Decisions must echo the request_id issued in the approval envelope.
    pub pending_approvals: HashMap<String, PendingApproval>,
    pub quit: Arc<AtomicBool>,
    pub turn_in_progress: bool,
    pub interrupted: bool,
    pub active_command_sessions: BTreeSet<u64>,
    /// The end of a pulse that waits for its last command session.
    pub turn_completion_pending: Option<UiUpdate>,
}

impl LocalApiTaskShared {
    pub fn new(
        task_id: String,
        envelope_tx: mpsc::UnboundedSender<String>,
        quit: Arc<AtomicBool>,
        memory_watermark_bytes: usize,
    ) -> Self {
        let (peer_update_tx, peer_update_rx) = mpsc::channel(PEER_EVENT_BUFFER);
        let delta_accumulator = Arc::new(DeltaAccumulator::new_with_peer_updates(
            memory_watermark_bytes,
            Some(peer_update_tx),
        ));

        Self {
            normalizer: RuntimeEnvelopeNormalizer::new_with_delta_accumulator(
                task_id,
                delta_accumulator,
            ),
            envelope_tx,
            peer_update_rx,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupted: false,
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: None,
        }
    }

    fn drain_peer_updates(&mut self) {
        while let Ok(update) = self.peer_update_rx.try_recv() {
            if self.recent_peer_updates.len() == RECENT_PEER_EVENT_LIMIT {
                self.recent_peer_updates.pop_front();
            }
            self.recent_peer_updates.push_back(update);
        }
    }
}

pub(crate) struct PendingApproval {
    pub capability: String,
    pub scope: String,
    pub response_tx: oneshot::Sender<bool>,
}

pub(crate) enum FrontendCommand {
    Interrupt,
}

pub(crate) struct LocalApiFrontend {
    initial_input: Option<String>,
    command_rx: mpsc::UnboundedReceiver<FrontendCommand>,
    quit: Arc<AtomicBool>,
}

impl LocalApiFrontend {
    pub fn new(
        initial_input: String,
        command_rx: mpsc::UnboundedReceiver<FrontendCommand>,
        quit: Arc<AtomicBool>,
    ) -> Self {
        Self {
            initial_input: Some(initial_input),
            command_rx,
            quit,
        }
    }

    pub fn should_quit(&self) -> bool {
        self.quit.load(Ordering::SeqCst)
    }
}

impl FrontendAdapter<LocalApiMode> for LocalApiFrontend {
    fn poll_user_input(&mut self, mode: &LocalApiMode) -> Option<InputOccurrence> {
        if let Ok(command) = self.command_rx.try_recv() {
            return match command {
                FrontendCommand::Interrupt => Some(InputOccurrence::Interrupt),
            };
        }

        if !mode.is_pulse_in_progress() {
            return self.initial_input.take().map(InputOccurrence::Text);
        }

        None
    }

    fn render(&mut self, _mode: &LocalApiMode) {}

    fn should_quit(&self) -> bool {
        self.quit.load(Ordering::SeqCst)
    }
}

pub(crate) struct LocalApiMode {
    shared: Arc<Mutex<LocalApiTaskShared>>,
}

impl LocalApiMode {
    pub fn new(shared: Arc<Mutex<LocalApiTaskShared>>) -> Self {
        Self { shared }
    }

    pub(crate) fn request_approval(
        shared: &mut LocalApiTaskShared,
        request: crate::state::ToolApprovalRequest,
    ) {
        if shared.interrupted || !shared.turn_in_progress || shared.quit.load(Ordering::SeqCst) {
            return;
        }
        let signal = approval_request_signal(&request);
        let (capability, scope) = match &signal {
            RuntimeSignal::ApprovalRequest {
                capability, scope, ..
            } => (capability.clone(), scope.clone()),
            _ => return,
        };
        let request_id = uuid::Uuid::new_v4().to_string();
        shared.pending_approvals.insert(
            request_id.clone(),
            PendingApproval {
                capability,
                scope,
                response_tx: request.response_tx,
            },
        );
        let mut envelope = shared.normalizer.emit_signal(signal);
        envelope.request_id = Some(request_id);
        Self::emit_envelopes(shared, vec![envelope]);
    }

    pub fn emit_envelopes(shared: &mut LocalApiTaskShared, envelopes: Vec<RuntimeEnvelope>) {
        shared.drain_peer_updates();
        for envelope in envelopes {
            if let Ok(json) = serde_json::to_string(&envelope) {
                let _ = shared.envelope_tx.send(json);
            }
        }
        shared.drain_peer_updates();
    }

    fn complete_turn_if_idle(shared: &mut LocalApiTaskShared) {
        if !shared.active_command_sessions.is_empty() {
            return;
        }
        if let Some(end) = shared.turn_completion_pending.take() {
            Self::end_pulse(shared, &end);
        }
    }

    fn end_pulse(shared: &mut LocalApiTaskShared, end: &UiUpdate) {
        let envelopes = shared.normalizer.normalize_ui_update(end, None);
        shared.active_command_sessions.clear();
        shared.turn_completion_pending = None;
        shared.pending_approvals.clear();
        shared.turn_in_progress = false;
        shared.quit.store(true, Ordering::SeqCst);
        Self::emit_envelopes(shared, envelopes);
    }
}

impl RuntimeMode for LocalApiMode {
    fn on_user_input(&mut self, input: String, ctx: &mut RuntimeContext) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        shared.pending_approvals.clear();
        shared.turn_in_progress = true;
        shared.interrupted = false;
        shared.active_command_sessions.clear();
        shared.turn_completion_pending = None;
        shared.quit.store(false, Ordering::SeqCst);
        let start = shared.normalizer.start_pulse(1, Some(input.clone()));
        Self::emit_envelopes(&mut shared, vec![start]);
        drop(shared);

        ctx.start_pulse_with_system_prompt_and_policy(input, None, PulseToolPolicy::Default, None);
    }

    fn on_interrupt(&mut self, ctx: &mut RuntimeContext) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !shared.turn_in_progress {
            return;
        }
        shared.interrupted = true;
        shared.pending_approvals.clear();
        drop(shared);
        ctx.cancel_pulse();
    }

    fn on_model_update(&mut self, update: UiUpdate, _ctx: &mut RuntimeContext) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        match update {
            UiUpdate::TranscriptLine(line) => {
                let envelopes = shared
                    .normalizer
                    .normalize_ui_update(&UiUpdate::TranscriptLine(line), None);
                Self::emit_envelopes(&mut shared, envelopes);
            }
            UiUpdate::StreamDelta(text) => {
                let envelopes = shared
                    .normalizer
                    .normalize_ui_update(&UiUpdate::StreamDelta(text), None);
                Self::emit_envelopes(&mut shared, envelopes);
            }
            UiUpdate::StreamBlockStart { index, block } => {
                let envelopes = shared
                    .normalizer
                    .normalize_ui_update(&UiUpdate::StreamBlockStart { index, block }, None);
                Self::emit_envelopes(&mut shared, envelopes);
            }
            UiUpdate::StreamBlockDelta { index, delta } => {
                let envelopes = shared
                    .normalizer
                    .normalize_ui_update(&UiUpdate::StreamBlockDelta { index, delta }, None);
                Self::emit_envelopes(&mut shared, envelopes);
            }
            UiUpdate::StreamBlockComplete { index } => {
                let envelopes = shared
                    .normalizer
                    .normalize_ui_update(&UiUpdate::StreamBlockComplete { index }, None);
                Self::emit_envelopes(&mut shared, envelopes);
            }
            UiUpdate::ToolApprovalRequest(request) => {
                Self::request_approval(&mut shared, request);
            }
            UiUpdate::Signal(_) | UiUpdate::ServerMetadata(_) => {}
            end @ UiUpdate::PulseComplete { .. } => {
                shared.turn_completion_pending = Some(end);
                Self::complete_turn_if_idle(&mut shared);
            }
            error @ UiUpdate::Error(_) => Self::end_pulse(&mut shared, &error),
            UiUpdate::CommandSessionStarted { session_id, .. } => {
                shared.active_command_sessions.insert(session_id);
            }
            UiUpdate::CommandSessionAttached { .. }
            | UiUpdate::ToolCallArgumentsUpdated { .. }
            | UiUpdate::EditLoopComplete { .. }
            | UiUpdate::ContextCompacted { .. } => {}
            UiUpdate::CommandSessionFinished { session_id } => {
                shared.active_command_sessions.remove(&session_id);
                Self::complete_turn_if_idle(&mut shared);
            }
        }
    }

    fn is_pulse_in_progress(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .turn_in_progress
    }
}

impl LocalApiState {
    pub fn new(config: Config) -> Self {
        let (session_task_signals, _) = broadcast::channel(SESSION_TASK_EVENT_BUFFER);
        Self {
            config,
            tasks: Arc::new(AsyncMutex::new(HashMap::new())),
            session_task_signals,
        }
    }

    pub fn publish_session_task_rollup(&self, snapshot: FacadeSessionTaskRollup) {
        let _ = self.session_task_signals.send(snapshot);
    }

    pub fn subscribe_session_task_signals(&self) -> broadcast::Receiver<FacadeSessionTaskRollup> {
        self.session_task_signals.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::mock_client::MockApiClient;
    use crate::runtime::PulseOutcome;
    use crate::runtime::json_handoff::{RuntimeEnvelope, RuntimeRequest};
    use crate::state::StreamBlock;
    use serde_json::json;
    use tokio_util::sync::CancellationToken;

    fn ended(outcome: PulseOutcome) -> UiUpdate {
        let tokens = Default::default();
        UiUpdate::PulseComplete { outcome, tokens }
    }

    #[tokio::test]
    async fn test_local_api_mode_interrupt_emits_cancelled_turn_end() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            normalizer: RuntimeEnvelopeNormalizer::new("task-1"),
            envelope_tx,
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupted: false,
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: None,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/app.rs".to_string(), &mut ctx);
        let _ = envelope_rx.recv().await.unwrap();
        mode.on_interrupt(&mut ctx);
        mode.on_model_update(ended(PulseOutcome::Cancelled), &mut ctx);

        let final_envelope: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(
            final_envelope.signal,
            RuntimeSignal::PulseEnd { ref status, .. } if status == "cancelled"
        ));
    }

    /// The worker says how the pulse ended. A cancel that came too late does not change it.
    #[tokio::test]
    async fn test_local_api_mode_interrupt_after_the_answer_is_completed() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = LocalApiTaskShared::new("task-1".into(), envelope_tx, quit, 1 << 20);
        let mut mode = LocalApiMode::new(Arc::new(Mutex::new(shared)));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let operator = ToolOperator::new(std::env::temp_dir());
        let conversation = ConversationManager::new(client, operator);
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/app.rs".to_string(), &mut ctx);
        mode.on_interrupt(&mut ctx);
        mode.on_model_update(ended(PulseOutcome::Completed), &mut ctx);
        drop(mode);

        let mut ends = Vec::new();
        while let Some(text) = envelope_rx.recv().await {
            let envelope: RuntimeEnvelope = serde_json::from_str(&text).unwrap();
            if let RuntimeSignal::PulseEnd { status, .. } = envelope.signal {
                ends.push(status);
            }
        }
        assert_eq!(ends, ["completed"]);
    }

    #[tokio::test]
    async fn test_local_api_mode_emits_approval_request_and_resolution() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            normalizer: RuntimeEnvelopeNormalizer::new("task-2"),
            envelope_tx,
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupted: false,
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: None,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
        let (response_tx, _response_rx) = tokio::sync::oneshot::channel();

        mode.on_user_input("review".to_string(), &mut ctx);
        let _ = envelope_rx.recv().await.unwrap();
        mode.on_model_update(
            UiUpdate::ToolApprovalRequest(crate::state::ToolApprovalRequest {
                tool_name: "run_command".to_string(),
                input_preview: "{}".to_string(),
                response_tx,
            }),
            &mut ctx,
        );

        let request: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(
            request.signal,
            RuntimeSignal::ApprovalRequest { .. }
        ));

        {
            let mut shared = shared.lock().unwrap();
            let pending = shared
                .pending_approvals
                .remove(request.request_id.as_ref().unwrap())
                .unwrap();
            let _ = pending.response_tx.send(true);
            let envelopes =
                shared
                    .normalizer
                    .normalize_runtime_request(&RuntimeRequest::ApproveCapability {
                        request_id: request.request_id.clone().unwrap(),
                        task_id: "task-2".to_string(),
                        capability: pending.capability,
                        scope: pending.scope,
                    });
            LocalApiMode::emit_envelopes(&mut shared, envelopes);
        }

        let resolved: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(
            resolved.signal,
            RuntimeSignal::ApprovalResolved { approved: true, .. }
        ));
    }

    #[tokio::test]
    async fn test_local_api_mode_emits_stream_sequence_in_order() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            normalizer: RuntimeEnvelopeNormalizer::new("task-seq"),
            envelope_tx,
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupted: false,
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: None,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/local_api.rs".to_string(), &mut ctx);
        mode.on_model_update(UiUpdate::StreamDelta("working".to_string()), &mut ctx);
        mode.on_model_update(ended(PulseOutcome::Completed), &mut ctx);

        let envelopes = [
            serde_json::from_str::<RuntimeEnvelope>(&envelope_rx.recv().await.unwrap()).unwrap(),
            serde_json::from_str::<RuntimeEnvelope>(&envelope_rx.recv().await.unwrap()).unwrap(),
            serde_json::from_str::<RuntimeEnvelope>(&envelope_rx.recv().await.unwrap()).unwrap(),
            serde_json::from_str::<RuntimeEnvelope>(&envelope_rx.recv().await.unwrap()).unwrap(),
            serde_json::from_str::<RuntimeEnvelope>(&envelope_rx.recv().await.unwrap()).unwrap(),
        ];

        let seqs: Vec<u64> = envelopes.iter().map(|envelope| envelope.seq).collect();
        assert_eq!(seqs, vec![1, 2, 3, 4, 5]);
        assert!(matches!(
            envelopes[0].signal,
            RuntimeSignal::PulseStart { .. }
        ));
        let final_text_index = match &envelopes[1].signal {
            RuntimeSignal::TranscriptBlockStart {
                index,
                block: StreamBlock::FinalText { content },
            } => {
                assert!(content.is_empty());
                *index
            }
            other => panic!("expected transcript final-text block start, got {other:?}"),
        };
        assert!(matches!(
            envelopes[2].signal,
            RuntimeSignal::TranscriptBlockDelta {
                index,
                ref delta,
            } if index == final_text_index && delta == "working"
        ));
        assert!(matches!(
            envelopes[3].signal,
            RuntimeSignal::TranscriptBlockComplete { index } if index == final_text_index
        ));
        assert!(matches!(
            envelopes[4].signal,
            RuntimeSignal::PulseEnd { ref status, .. } if status == "completed"
        ));
    }

    #[tokio::test]
    async fn test_local_api_mode_emits_transcript_block_signals() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared::new(
            "task-transcript".to_string(),
            envelope_tx,
            quit,
            crate::runtime::delta_accumulator::DEFAULT_DELTA_ACCUMULATOR_MEMORY_WATERMARK_BYTES,
        )));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/local_api.rs".to_string(), &mut ctx);
        let _: RuntimeEnvelope = serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        mode.on_model_update(
            UiUpdate::TranscriptLine("[edit loop: running validation]".to_string()),
            &mut ctx,
        );
        mode.on_model_update(
            UiUpdate::StreamBlockStart {
                index: 0,
                block: StreamBlock::ToolCall {
                    id: "provider-call-1".to_string(),
                    name: "read_file".to_string(),
                    input: json!({}),
                    status: crate::state::ToolStatus::Pending,
                },
            },
            &mut ctx,
        );
        mode.on_model_update(
            UiUpdate::StreamBlockDelta {
                index: 0,
                delta: "{\"path\":\"src/local_api.rs\"}".to_string(),
            },
            &mut ctx,
        );
        mode.on_model_update(UiUpdate::StreamBlockComplete { index: 0 }, &mut ctx);

        let transcript_line: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let transcript_block_start: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let tool_call: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        let transcript_block_delta: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let tool_call_arguments_delta: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let transcript_block_complete: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        assert!(matches!(
            transcript_line.signal,
            RuntimeSignal::TranscriptLine { ref line }
                if line == "[edit loop: running validation]"
        ));
        assert!(matches!(
            transcript_block_start.signal,
            RuntimeSignal::TranscriptBlockStart {
                index: 0,
                block: StreamBlock::ToolCall {
                    ref name,
                    ref input,
                    status: crate::state::ToolStatus::Pending,
                    ..
                }
            } if name == "read_file" && input == &json!({})
        ));
        assert!(matches!(
            tool_call.signal,
            RuntimeSignal::ToolCallStarted {
                ref tool_name,
                ref arguments,
                ..
            } if tool_name == "read_file" && arguments == &json!({})
        ));
        assert!(matches!(
            tool_call_arguments_delta.signal,
            RuntimeSignal::ToolCallArgumentsDelta {
                ref tool_name,
                ref delta,
                arguments: Some(ref arguments),
                ..
            } if tool_name.as_deref() == Some("read_file")
                && delta == "{\"path\":\"src/local_api.rs\"}"
                && arguments["path"] == "src/local_api.rs"
        ));
        assert!(matches!(
            transcript_block_delta.signal,
            RuntimeSignal::TranscriptBlockDelta {
                index: 0,
                ref delta,
            } if delta == "{\"path\":\"src/local_api.rs\"}"
        ));
        assert!(matches!(
            transcript_block_complete.signal,
            RuntimeSignal::TranscriptBlockComplete { index: 0 }
        ));

        {
            let shared = shared.lock().unwrap();
            assert!(matches!(
                shared.recent_peer_updates.front(),
                Some(PeerDelta::ToolStart { .. })
            ));
            assert!(
                shared
                    .recent_peer_updates
                    .iter()
                    .any(|delta| matches!(delta, PeerDelta::ToolDelta { .. }))
            );
            assert!(matches!(
                shared.recent_peer_updates.back(),
                Some(PeerDelta::ToolFinish { .. })
            ));
        }
    }

    #[tokio::test]
    async fn test_local_api_mode_materialized_tool_calls_seed_peer_updates() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared::new(
            "task-materialized-peer-updates".to_string(),
            envelope_tx,
            quit,
            crate::runtime::delta_accumulator::DEFAULT_DELTA_ACCUMULATOR_MEMORY_WATERMARK_BYTES,
        )));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/local_api.rs".to_string(), &mut ctx);
        let _: RuntimeEnvelope = serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        mode.on_model_update(
            UiUpdate::StreamBlockStart {
                index: 0,
                block: StreamBlock::ToolCall {
                    id: "provider-call-1".to_string(),
                    name: "read_file".to_string(),
                    input: json!({"path":"src/local_api.rs"}),
                    status: crate::state::ToolStatus::Pending,
                },
            },
            &mut ctx,
        );
        mode.on_model_update(UiUpdate::StreamBlockComplete { index: 0 }, &mut ctx);

        let transcript_block_start: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let tool_call: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let transcript_block_complete: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        assert!(matches!(
            transcript_block_start.signal,
            RuntimeSignal::TranscriptBlockStart {
                index: 0,
                block: StreamBlock::ToolCall {
                    ref name,
                    ref input,
                    status: crate::state::ToolStatus::Pending,
                    ..
                }
            } if name == "read_file" && input == &json!({"path":"src/local_api.rs"})
        ));
        assert!(matches!(
            tool_call.signal,
            RuntimeSignal::ToolCallStarted {
                ref tool_name,
                ref arguments,
                ..
            } if tool_name == "read_file" && arguments == &json!({"path":"src/local_api.rs"})
        ));
        assert!(matches!(
            transcript_block_complete.signal,
            RuntimeSignal::TranscriptBlockComplete { index: 0 }
        ));

        {
            let shared = shared.lock().unwrap();
            let peer_updates: Vec<_> = shared.recent_peer_updates.iter().cloned().collect();
            assert_eq!(peer_updates.len(), 3);
            assert!(matches!(
                peer_updates.first(),
                Some(PeerDelta::ToolStart { name, .. }) if name == "read_file"
            ));
            assert!(matches!(
                peer_updates.get(1),
                Some(PeerDelta::ToolDelta { partial_json, .. })
                    if partial_json == "{\"path\":\"src/local_api.rs\"}"
            ));
            assert!(matches!(
                peer_updates.last(),
                Some(PeerDelta::ToolFinish { .. })
            ));
        }
    }

    #[tokio::test]
    async fn test_local_api_mode_waits_for_command_sessions_before_turn_end() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            normalizer: RuntimeEnvelopeNormalizer::new("task-command-session"),
            envelope_tx,
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit: Arc::clone(&quit),
            turn_in_progress: false,
            interrupted: false,
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: None,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("run delayed command".to_string(), &mut ctx);
        let start: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(start.signal, RuntimeSignal::PulseStart { .. }));

        mode.on_model_update(
            UiUpdate::CommandSessionStarted {
                session_id: 41,
                command: "echo delayed".to_string(),
            },
            &mut ctx,
        );
        mode.on_model_update(ended(PulseOutcome::Completed), &mut ctx);

        {
            let shared = shared.lock().unwrap();
            assert!(shared.turn_in_progress);
            assert!(shared.turn_completion_pending.is_some());
            assert!(shared.active_command_sessions.contains(&41));
        }
        assert!(!quit.load(Ordering::SeqCst));
        assert!(envelope_rx.try_recv().is_err());

        mode.on_model_update(
            UiUpdate::CommandSessionFinished { session_id: 41 },
            &mut ctx,
        );

        let final_envelope: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(
            final_envelope.signal,
            RuntimeSignal::PulseEnd { ref status, .. } if status == "completed"
        ));

        {
            let shared = shared.lock().unwrap();
            assert!(!shared.turn_in_progress);
            assert!(shared.turn_completion_pending.is_none());
            assert!(shared.active_command_sessions.is_empty());
        }
        assert!(quit.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn test_local_api_mode_error_emits_failed_turn_end() {
        let (envelope_tx, mut envelope_rx) = mpsc::unbounded_channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            normalizer: RuntimeEnvelopeNormalizer::new("task-error"),
            envelope_tx,
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupted: false,
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: None,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = mpsc::unbounded_channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/local_api.rs".to_string(), &mut ctx);
        let start: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(start.signal, RuntimeSignal::PulseStart { .. }));
        mode.on_model_update(
            UiUpdate::Error("stream failed".to_string().into()),
            &mut ctx,
        );

        let error: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        let final_envelope: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        assert!(matches!(
            error.signal,
            RuntimeSignal::Error {
                ref code,
                ref message,
                recoverable: false,
            } if code == "runtime_error" && message == "stream failed"
        ));
        assert!(matches!(
            final_envelope.signal,
            RuntimeSignal::PulseEnd { ref status, .. } if status == "failed"
        ));
    }
}
