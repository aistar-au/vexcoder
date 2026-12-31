#[cfg(test)]
use crate::api::ApiClient;
use crate::app::FacadeSessionTaskRollup;
use crate::config::Config;
use crate::runtime::context::RuntimeContext;
pub(crate) use crate::runtime::delivery;
use crate::runtime::delta_accumulator::{DeltaAccumulator, PeerDelta};
use crate::runtime::frontend::{FrontendAdapter, InputOccurrence};
#[cfg(test)]
pub(crate) use crate::runtime::inbox;
use crate::runtime::json_handoff::{
    OrderError, PulseEndContext, RuntimeEnvelope, RuntimeRequest, RuntimeSignal,
    approval_request_signal, approval_resolution_signal,
};
use crate::runtime::mode::RuntimeMode;
use crate::runtime::task_run::TaskRun;
use crate::runtime::tokio::sync::{Mutex as AsyncMutex, broadcast, mpsc, oneshot};
use crate::runtime::tokio::time::{Instant, sleep_until};
use crate::runtime::{EditLoop, UiUpdate};
#[cfg(test)]
use crate::state::ConversationManager;
use crate::state::PulseToolPolicy;
#[cfg(test)]
use crate::tools::ToolOperator;
use crate::wire::scoped::{Repository, Version};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;
const REMOTE_TTL: std::time::Duration = std::time::Duration::from_secs(600);

#[cfg(all(test, unix))]
pub(crate) use crate::runtime::edit_loop::tests::declared_rename;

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
    pub run: TaskRun,
    #[cfg(test)]
    pub examples: Option<delivery::Observer>,
    pub peer_update_rx: mpsc::Receiver<PeerDelta>,
    pub recent_peer_updates: VecDeque<PeerDelta>,
    /// Decisions must echo the request_id issued in the approval envelope.
    pub pending_approvals: HashMap<String, PendingApproval>,
    pub quit: Arc<AtomicBool>,
    pub turn_in_progress: bool,
    pub interrupt: CancellationToken,
    pub active_command_sessions: BTreeSet<u64>,
    pub turn_completion_pending: bool,
}

impl LocalApiTaskShared {
    pub fn new(
        task_id: String,
        envelope_tx: delivery::Observer,
        quit: Arc<AtomicBool>,
        memory_watermark_bytes: usize,
    ) -> Self {
        let (peer_update_tx, peer_update_rx) = mpsc::channel(PEER_EVENT_BUFFER);
        let delta_accumulator = Arc::new(DeltaAccumulator::new_with_peer_updates(
            memory_watermark_bytes,
            Some(peer_update_tx),
        ));

        Self {
            run: TaskRun::new(task_id, delta_accumulator, envelope_tx),
            #[cfg(test)]
            examples: None,
            peer_update_rx,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupt: CancellationToken::new(),
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: false,
        }
    }

    fn version(&self) -> Version {
        self.run
            .normalizer
            .output
            .as_ref()
            .map(|o| o.version)
            .unwrap_or_default()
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
    repository: Option<Repository>,
    deadline: Instant,
    _timer: tokio_util::sync::DropGuard,
    pub frame_id: String,
    pub capability: String,
    pub scope: String,
    pub response_tx: oneshot::Sender<bool>,
}

impl LocalApiTaskShared {
    /// The task writer accepts the resolution before the waiting tool can
    /// publish its next status or redeem a grant.
    pub(crate) fn decide(
        &mut self,
        request: &RuntimeRequest,
        version: Version,
        repository: Option<Repository>,
    ) -> Result<(), &'static str> {
        const ABSENT: &str = "no_pending_approval";
        const UNAVAILABLE: &str = "approval_consumer_unavailable";
        if self.interrupt.is_cancelled()
            || !self.turn_in_progress
            || self.quit.load(Ordering::SeqCst)
        {
            self.pending_approvals.clear();
            return Err(ABSENT);
        }
        let id = request.request_id();
        if LocalApiMode::expire_approval(self, id) {
            return Err(ABSENT);
        }
        let pending = self.pending_approvals.get(id).ok_or(ABSENT)?;
        if self.version() != version || pending.repository != repository {
            return Err(ABSENT);
        }
        let signal = approval_resolution_signal(request).ok_or(ABSENT)?;
        let RuntimeSignal::ApprovalResolved {
            ref capability,
            ref scope,
            approved,
        } = signal
        else {
            return Err(ABSENT);
        };
        if pending.capability != *capability || (approved && pending.scope != *scope) {
            return Err(ABSENT);
        }
        let reply = self
            .run
            .normalizer
            .approval_reply(signal, id, &pending.frame_id)
            .map_err(|_| ABSENT)?;
        let pending = self.pending_approvals.remove(id).ok_or(ABSENT)?;
        if !pending.response_tx.is_closed() {
            if let Some(output) = self.run.normalizer.output.as_mut() {
                output.repository = repository;
            }
            let event = self.run.normalizer.commit_preview(reply);
            let accepted = event.is_ok();
            LocalApiMode::finish_publication(self, event.map(|frame| vec![frame]));
            if !accepted {
                return Err(ABSENT);
            }
            if pending.response_tx.send(approved).is_ok() {
                return Ok(());
            }
        }
        let error = RuntimeSignal::Error {
            code: UNAVAILABLE.into(),
            message: "Approval receiver unavailable".into(),
            recoverable: true,
        };
        let event = self
            .run
            .normalizer
            .approval_reply(error, id, &pending.frame_id)
            .and_then(|event| self.run.normalizer.commit_preview(event));
        LocalApiMode::finish_publication(self, event.map(|frame| vec![frame]));
        Err(UNAVAILABLE)
    }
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
    edit_loop: Option<EditLoop>,
    shared: Arc<Mutex<LocalApiTaskShared>>,
}

impl LocalApiMode {
    pub fn new(shared: Arc<Mutex<LocalApiTaskShared>>) -> Self {
        Self {
            shared,
            edit_loop: None,
        }
    }

    pub(crate) fn for_input(
        mut self,
        config: &Config,
        task_id: &str,
        input: &str,
    ) -> anyhow::Result<Self> {
        if EditLoop::has_policy(input) {
            let (sandbox, _) = crate::runtime::resolve_configured_sandbox(&config.sandbox)?;
            self.edit_loop = Some(
                EditLoop::new(task_id.into())
                    .with_working_dir(config.working_dir.clone())
                    .with_profile(config.model_profile.clone())
                    .with_sandbox(sandbox),
            );
        }
        Ok(self)
    }

    pub(crate) fn schedule_approval(
        &self,
        shared: &mut LocalApiTaskShared,
        request: crate::state::ToolApprovalRequest,
    ) {
        if let Some((id, deadline, timer)) = Self::request_approval(shared, request) {
            let owner = Arc::downgrade(&self.shared);
            crate::runtime::tokio::spawn(async move {
                crate::runtime::tokio::select! {
                    _ = timer.cancelled() => return,
                    _ = sleep_until(deadline) => {}
                }
                if let Some(owner) = owner.upgrade() {
                    let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
                    Self::expire_approval(&mut state, &id);
                }
            });
        }
    }

    pub(crate) fn request_approval(
        shared: &mut LocalApiTaskShared,
        request: crate::state::ToolApprovalRequest,
    ) -> Option<(String, Instant, CancellationToken)> {
        if shared.interrupt.is_cancelled()
            || !shared.turn_in_progress
            || shared.quit.load(Ordering::SeqCst)
        {
            return None;
        }
        // A v1 decision carries a capability and duration. Repository access
        // requires the operator to see the account, repository and operation.
        let protected = request.tool_name == crate::state::ToolApprovalRequest::REPOSITORY;
        let repository = if protected && shared.version() == Version::V2 {
            Repository::preview(&request.input_preview)
                .filter(|s| shared.run.normalizer.owns_task(&s.task))
        } else {
            None
        };
        if protected && repository.is_none() {
            let error = shared.run.normalizer.emit_error(
                "unsupported_scope".into(),
                "Repository access requires a scoped approval.".into(),
                true,
                PulseEndContext::default(),
            );
            Self::finish_publication(shared, error);
            return None;
        }
        let signal = approval_request_signal(&request);
        if let Some(output) = shared.run.normalizer.output.as_mut() {
            output.repository = repository.clone();
        }
        let (capability, scope) = match &signal {
            RuntimeSignal::ApprovalRequest {
                capability, scope, ..
            } => (capability.clone(), scope.clone()),
            _ => return None,
        };
        let request_id = request.request_id;
        let envelope = match shared.run.normalizer.approval(
            signal,
            request_id.clone(),
            request.call_id.as_deref(),
        ) {
            Ok(frame) => frame,
            Err(error) => {
                Self::finish_publication(shared, Err(error));
                return None;
            }
        };
        let deadline = Instant::now() + REMOTE_TTL;
        let timer = CancellationToken::new();
        shared.pending_approvals.insert(
            request_id.clone(),
            PendingApproval {
                repository,
                deadline,
                _timer: timer.clone().drop_guard(),
                frame_id: envelope.frame_id.clone(),
                capability,
                scope,
                response_tx: request.response_tx,
            },
        );
        Self::finish_publication(shared, Ok(vec![envelope]));
        Some((request_id, deadline, timer))
    }

    // The reply and the timer check the same deadline under the task lock.
    pub(crate) fn expire_approval(shared: &mut LocalApiTaskShared, id: &str) -> bool {
        if shared
            .pending_approvals
            .get(id)
            .is_none_or(|entry| Instant::now() < entry.deadline)
        {
            return false;
        }
        if shared.turn_in_progress
            && !shared.interrupt.is_cancelled()
            && !shared.quit.load(Ordering::SeqCst)
        {
            let frames = shared.run.normalizer.emit_error(
                "approval_expired".into(),
                "The approval window ended after 600 seconds.".into(),
                false,
                PulseEndContext::default(),
            );
            Self::finish_publication(shared, frames);
            shared.turn_in_progress = false;
            shared.quit.store(true, Ordering::SeqCst);
            shared.interrupt.cancel();
        }
        shared.pending_approvals.clear();
        true
    }

    pub fn finish_publication(
        shared: &mut LocalApiTaskShared,
        envelopes: Result<Vec<RuntimeEnvelope>, OrderError>,
    ) {
        let _frames = match envelopes {
            Ok(frames) => frames,
            Err(error) => {
                shared.pending_approvals.clear();
                shared.turn_in_progress = false;
                shared.quit.store(true, Ordering::SeqCst);
                let Ok(frames) = shared.run.normalizer.emit_error(
                    "invalid_runtime_envelope".into(),
                    error.to_string(),
                    false,
                    PulseEndContext::default(),
                ) else {
                    return;
                };
                frames
            }
        };
        if _frames
            .last()
            .is_some_and(|frame| matches!(frame.signal, RuntimeSignal::PulseEnd { .. }))
            && std::env::var("VEX_READ_METRICS").as_deref() == Ok("1")
        {
            use std::io::Write;
            let peak = crate::tools::memory::Memory::default().peak();
            let _ = writeln!(std::io::stderr().lock(), "VEX_RETAINED_PEAK {peak}");
        }
        #[cfg(test)]
        if let Some(examples) = shared.examples.as_mut() {
            for frame in _frames {
                examples.on_accepted(crate::runtime::task_run::AcceptedFrame::example(frame));
            }
        }
        shared.drain_peer_updates();
    }

    fn complete_turn_if_idle(shared: &mut LocalApiTaskShared) {
        if !shared.turn_completion_pending || !shared.active_command_sessions.is_empty() {
            return;
        }

        let envelopes = shared
            .run
            .normalizer
            .normalize_ui_update(&UiUpdate::PulseComplete, Some(PulseEndContext::default()));
        shared.turn_completion_pending = false;
        shared.pending_approvals.clear();
        shared.turn_in_progress = false;
        shared.quit.store(true, Ordering::SeqCst);
        Self::finish_publication(shared, envelopes);
    }
}

impl RuntimeMode for LocalApiMode {
    fn on_user_input(&mut self, input: String, ctx: &mut RuntimeContext) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        shared.pending_approvals.clear();
        shared.turn_in_progress = true;
        shared.active_command_sessions.clear();
        shared.turn_completion_pending = false;
        shared.quit.store(false, Ordering::SeqCst);
        let start = shared.run.normalizer.start_pulse(1, Some(input.clone()));
        if let Ok(first) = &start {
            ctx.bind_task(&first.task_id, None);
        }
        Self::finish_publication(&mut shared, start.map(|frame| vec![frame]));
        if shared.quit.load(Ordering::SeqCst) {
            return;
        }
        if shared.interrupt.is_cancelled() {
            drop(shared);
            self.on_model_update(UiUpdate::PulseCancelled, ctx);
            return;
        }
        shared.interrupt = ctx.interrupt_token();
        drop(shared);

        if ctx.project_results {
            let owner = self.shared.clone();
            ctx.project(move |update, tokens| {
                let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
                let run = &mut state.run;
                let observer = run.normalizer.output.take();
                let result = run.ingest(update, tokens);
                run.normalizer.output = observer;
                result?;
                Ok(run.drain())
            });
        }
        if let Some(driver) = &self.edit_loop {
            ctx.start_edit_loop(driver.clone(), input);
        } else {
            ctx.start_pulse_with_system_prompt_and_policy(
                input,
                None,
                PulseToolPolicy::LocalApi,
                None,
            );
        }
    }

    fn on_interrupt(&mut self, ctx: &mut RuntimeContext) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !shared.turn_in_progress || shared.turn_completion_pending {
            return;
        }
        ctx.cancel_pulse();
        shared.pending_approvals.clear();
    }

    fn on_accepted(
        &mut self,
        frame: &std::sync::Arc<crate::runtime::AcceptedFrame>,
        _ctx: &RuntimeContext,
    ) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = shared.run.normalizer.output.as_mut() {
            tx.on_accepted(frame.clone());
        }
        shared.drain_peer_updates();
        if frame.verdict.is_some() {
            shared.active_command_sessions.clear();
            shared.turn_completion_pending = false;
            shared.pending_approvals.clear();
            shared.turn_in_progress = false;
            shared.quit.store(true, Ordering::SeqCst);
        }
    }

    fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        match update {
            UiUpdate::Accepted(frame) => {
                drop(shared);
                self.on_accepted(&frame, ctx);
            }
            UiUpdate::ValidationReady(_) => {}
            UiUpdate::ToolApprovalRequest(request) => {
                self.schedule_approval(&mut shared, request);
            }
            UiUpdate::PulseComplete if !shared.active_command_sessions.is_empty() => {
                shared.turn_completion_pending = true;
            }
            UiUpdate::ServerMetadata(_)
            | UiUpdate::TranscriptLine(_)
            | UiUpdate::StreamDelta(_)
            | UiUpdate::StreamBlockStart { .. }
            | UiUpdate::StreamBlockDelta { .. }
            | UiUpdate::StreamBlockComplete { .. }
            | UiUpdate::EditLoopComplete { .. }
            | UiUpdate::PulseComplete
            | UiUpdate::PulseCancelled
            | UiUpdate::PulseLimitReached { .. }
            | UiUpdate::Error(_)
            | UiUpdate::StreamError { .. } => {
                let frames = shared
                    .run
                    .ingest(update, ctx.session_tokens_rollup().last_pulse());
                if frames.as_ref().is_ok_and(|f| {
                    f.last()
                        .is_some_and(|e| matches!(e.signal, RuntimeSignal::PulseEnd { .. }))
                }) {
                    shared.active_command_sessions.clear();
                    shared.turn_completion_pending = false;
                    shared.pending_approvals.clear();
                    shared.turn_in_progress = false;
                    shared.quit.store(true, Ordering::SeqCst);
                }
                Self::finish_publication(&mut shared, frames);
            }
            UiUpdate::CommandSessionStarted { session_id, .. } => {
                shared.active_command_sessions.insert(session_id);
            }
            UiUpdate::CommandSessionAttached { .. } | UiUpdate::ContextCompacted { .. } => {}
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
    use crate::runtime::json_handoff::{RuntimeEnvelope, RuntimeRequest};
    use crate::state::StreamBlock;
    use serde_json::json;

    #[tokio::test]
    async fn test_local_api_mode_interrupt_emits_cancelled_turn_end() {
        let (envelope_tx, mut envelope_rx) = delivery::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            run: TaskRun::fixture("task-1"),
            examples: Some(envelope_tx),
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupt: CancellationToken::new(),
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: false,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = inbox::channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/app.rs".to_string(), &mut ctx);
        let _ = envelope_rx.recv().await.unwrap();
        mode.on_interrupt(&mut ctx);
        mode.on_model_update(UiUpdate::PulseCancelled, &mut ctx);

        let final_envelope: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(
            final_envelope.signal,
            RuntimeSignal::PulseEnd { ref status, .. } if status == "cancelled"
        ));
    }

    #[tokio::test]
    async fn test_local_api_mode_emits_approval_request_and_resolution() {
        let (envelope_tx, mut envelope_rx) = delivery::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            run: TaskRun::fixture("task-2"),
            examples: Some(envelope_tx),
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupt: CancellationToken::new(),
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: false,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = inbox::channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
        let (response_tx, _response_rx) = tokio::sync::oneshot::channel();

        mode.on_user_input("review".to_string(), &mut ctx);
        let _ = envelope_rx.recv().await.unwrap();
        mode.on_model_update(
            UiUpdate::ToolApprovalRequest(crate::state::ToolApprovalRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                call_id: None,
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
            let envelopes = shared.run.normalizer.normalize_runtime_request(
                &RuntimeRequest::ApproveCapability {
                    request_id: request.request_id.clone().unwrap(),
                    task_id: "task-2".to_string(),
                    capability: pending.capability,
                    scope: pending.scope,
                },
            );
            LocalApiMode::finish_publication(&mut shared, envelopes);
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
        let (envelope_tx, mut envelope_rx) = delivery::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            run: TaskRun::fixture("task-seq"),
            examples: Some(envelope_tx),
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupt: CancellationToken::new(),
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: false,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = inbox::channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/local_api.rs".to_string(), &mut ctx);
        mode.on_model_update(UiUpdate::StreamDelta("working".to_string()), &mut ctx);
        mode.on_model_update(UiUpdate::PulseComplete, &mut ctx);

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
        let (envelope_tx, mut envelope_rx) = delivery::channel();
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
        let (update_tx, _update_rx) = inbox::channel();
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

        let tool_call: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        let tool_call_arguments_delta: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        assert!(matches!(
            transcript_line.signal,
            RuntimeSignal::TranscriptLine { ref line }
                if line == "[edit loop: running validation]"
        ));
        assert!(envelope_rx.try_recv().is_err());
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
        assert!(envelope_rx.try_recv().is_err());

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
        let (envelope_tx, mut envelope_rx) = delivery::channel();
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
        let (update_tx, _update_rx) = inbox::channel();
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

        let tool_call: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();

        assert!(envelope_rx.try_recv().is_err());
        assert!(matches!(
            tool_call.signal,
            RuntimeSignal::ToolCallStarted {
                ref tool_name,
                ref arguments,
                ..
            } if tool_name == "read_file" && arguments == &json!({"path":"src/local_api.rs"})
        ));
        assert!(envelope_rx.try_recv().is_err());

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
        let (envelope_tx, mut envelope_rx) = delivery::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            run: TaskRun::fixture("task-command-session"),
            examples: Some(envelope_tx),
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit: Arc::clone(&quit),
            turn_in_progress: false,
            interrupt: CancellationToken::new(),
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: false,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = inbox::channel();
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
        mode.on_model_update(UiUpdate::PulseComplete, &mut ctx);
        mode.on_interrupt(&mut ctx);

        {
            let shared = shared.lock().unwrap();
            assert!(shared.turn_in_progress);
            assert!(shared.turn_completion_pending);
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
            assert!(!shared.turn_completion_pending);
            assert!(shared.active_command_sessions.is_empty());
        }
        assert!(quit.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn test_local_api_mode_error_emits_failed_turn_end() {
        let (envelope_tx, mut envelope_rx) = delivery::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(LocalApiTaskShared {
            run: TaskRun::fixture("task-error"),
            examples: Some(envelope_tx),
            peer_update_rx: mpsc::channel(1).1,
            recent_peer_updates: VecDeque::new(),
            pending_approvals: HashMap::new(),
            quit,
            turn_in_progress: false,
            interrupt: CancellationToken::new(),
            active_command_sessions: BTreeSet::new(),
            turn_completion_pending: false,
        }));
        let mut mode = LocalApiMode::new(Arc::clone(&shared));
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
        let conversation =
            ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
        let (update_tx, _update_rx) = inbox::channel();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());

        mode.on_user_input("review src/local_api.rs".to_string(), &mut ctx);
        let start: RuntimeEnvelope =
            serde_json::from_str(&envelope_rx.recv().await.unwrap()).unwrap();
        assert!(matches!(start.signal, RuntimeSignal::PulseStart { .. }));
        mode.on_model_update(UiUpdate::Error("stream failed".to_string()), &mut ctx);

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
