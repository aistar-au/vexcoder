use crate::runtime::{EditLoop, PulseOutcome, UiUpdate};
use crate::state::{ConversationManager, ConversationStreamUpdate, PulseToolPolicy, StreamBlock};
use crate::types::{Content, ContentBlock};
use crate::usage::{PulseTokens, SessionTokens, estimate_tokens};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::{Mutex, mpsc};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct RuntimeContext {
    pub(crate) project_results: bool,
    worker: Arc<StdMutex<Option<tokio::task::JoinHandle<()>>>>,
    conversation: Arc<Mutex<ConversationManager>>,
    update_tx: crate::runtime::inbox::Sender,
    cancel: CancellationToken,
    session_tokens: Arc<StdMutex<SessionTokens>>,
}

#[derive(PartialEq, Eq)]
pub(crate) enum EditReply {
    Answered,
    Empty,
    CutOff,
}

pub(crate) struct EditTurnResult {
    pub ledger: crate::tools::pulse_ledger::PulseLedger,
    pub checks: super::edit_loop::FileChecks,
    pub reply: EditReply,
}

impl RuntimeContext {
    pub fn new(
        conversation: ConversationManager,
        update_tx: crate::runtime::inbox::Sender,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            project_results: false,
            worker: Arc::default(),
            conversation: Arc::new(Mutex::new(conversation)),
            update_tx,
            cancel,
            session_tokens: Arc::new(StdMutex::new(SessionTokens::default())),
        }
    }

    pub(crate) fn bind_task(&self, id: &str, record: Option<super::TaskDocument>) {
        self.conversation
            .try_lock()
            .expect("task setup precedes input")
            .bind_task(id, record);
    }

    pub(crate) fn project(
        &mut self,
        mut accept: impl FnMut(
            UiUpdate,
            PulseTokens,
        ) -> Result<
            Vec<Arc<super::AcceptedFrame>>,
            super::json_handoff::OrderError,
        > + Send
        + 'static,
    ) {
        let usage = self.session_tokens.clone();
        self.update_tx.project(move |u| {
            let tokens = usage.lock().unwrap_or_else(|e| e.into_inner()).last_pulse();
            accept(u, tokens)
        });
    }

    pub(crate) fn project_local(&mut self, mut writer: super::task_run::TaskRun) {
        self.project(move |u, tokens| {
            writer.ingest(u, tokens)?;
            Ok(writer.drain())
        });
    }

    fn submit(
        &mut self,
        prompt: PulsePrompt,
        work: impl std::future::Future<Output = UiUpdate> + Send + 'static,
    ) {
        use futures::FutureExt;
        let mut slot = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        let conversation = self.conversation.clone();
        let tx = self.update_tx.clone();
        self.update_tx.finish_setup();
        if !matches!(prompt, PulsePrompt::Supplement(None))
            && let Ok(manager) = conversation.try_lock()
        {
            prompt.apply(&manager);
        }
        *slot = Some(tokio::spawn(async move {
            prompt.apply(&*conversation.lock().await);
            let end = std::panic::AssertUnwindSafe(work)
                .catch_unwind()
                .await
                .unwrap_or_else(|_| UiUpdate::Error("Pulse worker stopped unexpectedly.".into()));
            PulsePrompt::Supplement(None).apply(&*conversation.lock().await);
            tx.publish(end).await;
        }));
    }

    pub fn start_pulse(&mut self, input: String) {
        self.start_turn_with_system_prompt(input, None);
    }

    pub fn start_turn_with_system_prompt(
        &mut self,
        input: String,
        supplementary_system_prompt: Option<String>,
    ) {
        self.start_pulse_with_system_prompt_and_policy(
            input,
            supplementary_system_prompt,
            PulseToolPolicy::Default,
            None,
        );
    }

    pub fn start_pulse_with_system_prompt_and_policy(
        &mut self,
        input: String,
        supplementary_system_prompt: Option<String>,
        turn_tool_policy: PulseToolPolicy,
        shared_prefix_context: Option<String>,
    ) {
        if tokio::runtime::Handle::try_current().is_err() {
            self.update_tx.startup_error(UiUpdate::Error(
                "runtime error: start_pulse requires active Tokio runtime".to_string(),
            ));
            return;
        }

        let turn_cancel = self.cancel.child_token();
        let conversation = Arc::clone(&self.conversation);
        let session_tokens = Arc::clone(&self.session_tokens);
        let input_for_estimate = input.clone();
        let shared_prefix_context = shared_prefix_context
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        let supervisor = self.clone();
        self.submit(
            PulsePrompt::Supplement(supplementary_system_prompt),
            async move {
                let (delta_tx, delta_rx) = mpsc::unbounded_channel::<ConversationStreamUpdate>();
                let mut mgr = Arc::clone(&conversation).lock_owned().await;
                let results = mgr.start_file_turn(turn_cancel.clone());
                let worker_tx = delta_tx.clone();
                let worker = tokio::spawn(async move {
                    let result = mgr
                        .send_message_with_policy(
                            input,
                            Some(&worker_tx),
                            turn_tool_policy,
                            shared_prefix_context,
                        )
                        .await;
                    let turn_tokens = mgr.take_last_turn_tokens();
                    (result, turn_tokens, mgr.pulse_limit())
                });

                let send_result = supervisor
                    .supervise_turn(worker, &turn_cancel, results, delta_tx, delta_rx)
                    .await;

                match send_result {
                    Ok((Ok(response_text), turn_tokens, limit)) => {
                        let recorded =
                            normalize_turn_tokens(&input_for_estimate, &response_text, turn_tokens);
                        if let Ok(mut tokens) = session_tokens.lock() {
                            tokens.record_pulse(recorded);
                        }
                        match limit {
                            Some(max_turns) => UiUpdate::PulseLimitReached { max_turns },
                            None => UiUpdate::PulseComplete,
                        }
                    }
                    Ok((Err(error), ..)) => match error.downcast::<crate::state::StreamFailure>() {
                        Ok(failure) => UiUpdate::StreamError {
                            code: failure.code,
                            message: failure.message,
                        },
                        Err(other) => UiUpdate::Error(other.to_string()),
                    },
                    Err(e) => {
                        if e.is_cancelled() {
                            UiUpdate::PulseCancelled
                        } else {
                            UiUpdate::Error(e.to_string())
                        }
                    }
                }
            },
        );
    }

    async fn supervise_turn<T>(
        &self,
        mut worker: tokio::task::JoinHandle<T>,
        turn_cancel: &CancellationToken,
        results: Arc<tokio::sync::RwLock<()>>,
        delta_tx: mpsc::UnboundedSender<ConversationStreamUpdate>,
        mut delta_rx: mpsc::UnboundedReceiver<ConversationStreamUpdate>,
    ) -> Result<T, tokio::task::JoinError> {
        // A started file operation must return its result first. A queued one
        // observes the same token and can stop before its thread starts.
        let stop = async {
            turn_cancel.cancelled().await;
            results.write().await
        };
        tokio::pin!(stop);
        let mut open = std::collections::BTreeSet::new();
        let mut forward = |update| {
            match &update {
                ConversationStreamUpdate::BlockStart {
                    index,
                    block: StreamBlock::Thinking { .. } | StreamBlock::FinalText { .. },
                } => {
                    open.insert(*index);
                }
                ConversationStreamUpdate::BlockComplete { index } => {
                    open.remove(index);
                }
                _ => {}
            }
            self.update_tx.publish(screen_update(update))
        };
        let send_result = loop {
            tokio::select! {
                result = &mut worker => break result,
                _ = &mut stop => {
                    worker.abort();
                    break worker.await;
                }
                Some(update) = delta_rx.recv() => forward(update).await,
            }
        };

        // A late cancellation can race a committed answer. Only a failed
        // join needs recovery. Forward every recorded update before the end.
        {
            let mut manager = self.conversation.lock().await;
            manager.set_cancel(CancellationToken::new());
            if let Err(error) = &send_result {
                let outcome = if error.is_cancelled() {
                    PulseOutcome::Cancelled
                } else {
                    PulseOutcome::Failed {
                        message: error.to_string(),
                    }
                };
                manager.abandon_pulse(outcome, Some(&delta_tx));
            }
        }
        drop(delta_tx);
        while let Ok(update) = delta_rx.try_recv() {
            forward(update).await;
        }
        for index in open {
            self.update_tx
                .publish(UiUpdate::StreamBlockComplete { index })
                .await;
        }

        send_result
    }

    pub fn start_edit_loop(&mut self, mut edit_loop: EditLoop, instruction: String) {
        if tokio::runtime::Handle::try_current().is_err() {
            self.update_tx.startup_error(UiUpdate::Error(
                "runtime error: start_edit_loop requires active Tokio runtime".to_string(),
            ));
            return;
        }

        let loop_cancel = self.cancel.child_token();
        let mut loop_ctx = self.clone();
        let system_prompt = match edit_loop.profile.system_prompt_text() {
            Ok(text) => text.to_string(),
            Err(e) => {
                self.update_tx
                    .startup_error(UiUpdate::Error(format!("edit loop profile error: {e}")));
                return;
            }
        };

        self.submit(PulsePrompt::Edit(system_prompt), async move {
            match edit_loop
                .run(instruction, &mut loop_ctx, &loop_cancel)
                .await
            {
                Ok(outcome) => UiUpdate::EditLoopComplete {
                    outcome,
                    last_validation_result: edit_loop.last_validation_result().cloned(),
                },
                Err(error) => UiUpdate::Error(error.to_string()),
            }
        });
    }

    pub(crate) async fn drive_edit_turn(
        &self,
        input: String,
        read_only: bool,
        ledger: crate::tools::pulse_ledger::PulseLedger,
        mut checks: super::edit_loop::FileChecks,
        cancel: &CancellationToken,
    ) -> anyhow::Result<EditTurnResult> {
        let (delta_tx, delta_rx) = mpsc::unbounded_channel::<ConversationStreamUpdate>();
        let mut mgr = Arc::clone(&self.conversation).lock_owned().await;
        let results = mgr.start_file_turn(cancel.clone());
        let worker_tx = delta_tx.clone();
        let input_for_estimate = input.clone();
        let send_handle = tokio::spawn(async move {
            mgr.ledger = ledger;
            let result = mgr
                .send_turn(
                    input,
                    Some(&worker_tx),
                    PulseToolPolicy::EditLoop { read_only },
                    None,
                    Some(&mut checks),
                )
                .await;
            (
                result,
                std::mem::take(&mut mgr.ledger),
                checks,
                mgr.take_last_turn_tokens(),
            )
        });

        match self
            .supervise_turn(send_handle, cancel, results, delta_tx, delta_rx)
            .await
        {
            Ok((result, ledger, checks, usage)) => {
                let (response, reply) = match result {
                    Ok(text) if text.trim().is_empty() => (text, EditReply::Empty),
                    Ok(text) => (text, EditReply::Answered),
                    Err(error) if error.is::<super::edit_loop::CutOffEdit>() => {
                        (String::new(), EditReply::CutOff)
                    }
                    Err(error) => return Err(error),
                };
                if let Ok(mut tokens) = self.session_tokens.lock() {
                    tokens.record_pulse(normalize_turn_tokens(
                        &input_for_estimate,
                        &response,
                        usage,
                    ));
                }
                Ok(EditTurnResult {
                    ledger,
                    checks,
                    reply,
                })
            }
            Err(e) => Err(anyhow::anyhow!("edit pulse task failed: {e}")),
        }
    }

    pub fn set_model_name(&self, name: String) -> Result<(), &'static str> {
        let conversation = self
            .conversation
            .try_lock()
            .map_err(|_| "model switch unavailable while runtime state is busy")?;
        conversation.set_model_name(name);
        Ok(())
    }

    #[cfg(test)]
    pub fn test_message_count_try_lock(&self) -> Option<usize> {
        self.conversation
            .try_lock()
            .ok()
            .map(|mgr| mgr.messages_for_api().len())
    }

    #[cfg(test)]
    pub(crate) async fn test_task_status(&self) -> crate::runtime::task_state::TaskStatus {
        self.conversation
            .lock()
            .await
            .task_doc()
            .unwrap()
            .info
            .status
            .clone()
    }

    #[cfg(test)]
    pub async fn test_message_count(&self) -> usize {
        self.conversation.lock().await.messages_for_api().len()
    }

    #[cfg(test)]
    pub fn test_root_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    #[cfg(test)]
    pub fn test_system_prompt_try_lock(&self) -> Option<String> {
        self.conversation
            .try_lock()
            .ok()
            .map(|manager| manager.client().test_system_prompt())
    }

    #[cfg(test)]
    pub async fn test_system_prompt(&self) -> String {
        let manager = self.conversation.lock().await;
        manager.client().test_system_prompt()
    }

    #[cfg(test)]
    pub async fn test_model_name(&self) -> String {
        self.conversation.lock().await.model_name()
    }

    #[cfg(test)]
    pub fn test_record_session_pulse(&self, pulse: PulseTokens) {
        if let Ok(mut tokens) = self.session_tokens.lock() {
            tokens.record_pulse(pulse);
        }
    }

    pub fn cancel_pulse(&mut self) {
        self.cancel.cancel();
        self.cancel = CancellationToken::new();
    }

    pub async fn shutdown_resources(&mut self) {
        self.cancel.cancel();
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(worker) = worker
            && let Err(error) = worker.await
        {
            tracing::warn!(%error,"Pulse worker stopped during shutdown");
        }
        let mut conversation = self.conversation.lock().await;
        conversation.shutdown_resources().await;
        self.cancel = CancellationToken::new();
    }

    /// For the local API interrupt handler, which must signal the turn before
    /// dropping the approval sender, even if the frontend has not polled yet.
    pub(crate) fn interrupt_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    pub fn turn_cancellation_token(&self) -> CancellationToken {
        self.cancel.child_token()
    }

    pub async fn emit_turn_complete(&self) {
        self.update_tx.publish(UiUpdate::PulseComplete).await;
    }

    pub async fn emit_command_session_attached(&self, session_id: u64, pid: Option<u32>) {
        self.update_tx
            .publish(UiUpdate::CommandSessionAttached { session_id, pid })
            .await;
    }

    pub async fn emit_command_session_finished(&self, session_id: u64) {
        self.update_tx
            .publish(UiUpdate::CommandSessionFinished { session_id })
            .await;
    }

    pub fn clear_conversation(&self) {
        if let Ok(mut conversation) = self.conversation.try_lock() {
            conversation.clear_messages();
            return;
        }

        if tokio::runtime::Handle::try_current().is_ok() {
            let conversation = Arc::clone(&self.conversation);
            tokio::spawn(async move {
                conversation.lock().await.clear_messages();
            });
            return;
        }

        self.conversation.blocking_lock().clear_messages();
    }

    pub fn seed_from_working_set(&self, record: crate::runtime::WorkingSetRecord) {
        if let Ok(mut conversation) = self.conversation.try_lock() {
            conversation.seed_from_working_set(record);
            return;
        }

        if tokio::runtime::Handle::try_current().is_ok() {
            let conversation = Arc::clone(&self.conversation);
            tokio::spawn(async move {
                conversation.lock().await.seed_from_working_set(record);
            });
            return;
        }

        self.conversation
            .blocking_lock()
            .seed_from_working_set(record);
    }

    pub fn pop_undo_checkpoint(&self) -> Option<crate::state::UndoCheckpoint> {
        if let Ok(mut conversation) = self.conversation.try_lock() {
            return conversation.pop_undo_checkpoint();
        }
        self.conversation.blocking_lock().pop_undo_checkpoint()
    }

    pub fn undo_stack_len(&self) -> usize {
        if let Ok(conversation) = self.conversation.try_lock() {
            return conversation.undo_stack_len();
        }
        self.conversation.blocking_lock().undo_stack_len()
    }

    pub fn is_undo_enabled(&self) -> bool {
        if let Ok(conversation) = self.conversation.try_lock() {
            return conversation.is_undo_enabled();
        }
        self.conversation.blocking_lock().is_undo_enabled()
    }

    pub async fn emit_transcript_line(&self, line: String) {
        self.update_tx.publish(UiUpdate::TranscriptLine(line)).await;
    }

    pub fn session_tokens_rollup(&self) -> SessionTokens {
        self.session_tokens
            .lock()
            .map(|tokens| *tokens)
            .unwrap_or_default()
    }

    pub fn reset_session_tokens(&self) {
        if let Ok(mut tokens) = self.session_tokens.lock() {
            tokens.reset();
        }
    }

    pub fn estimated_conversation_tokens(&self) -> usize {
        self.conversation
            .try_lock()
            .ok()
            .map(|conversation| estimate_token_count(&conversation.messages_for_api()))
            .unwrap_or(0)
    }

    pub async fn populate_local_server_info(&self) {
        let client = {
            let manager = self.conversation.lock().await;
            manager.client()
        };
        client.populate_server_info().await;
    }
}

enum PulsePrompt {
    Supplement(Option<String>),
    Edit(String),
}

impl PulsePrompt {
    fn apply(&self, manager: &ConversationManager) {
        let client = manager.client();
        let extra = match self {
            Self::Supplement(text) => text.clone(),
            Self::Edit(_) if client.uses_compact_prompt() => None,
            Self::Edit(text) => Some(text.clone()),
        };
        client.set_supplementary_system_prompt(merge_supplementary_prompt(
            extra,
            manager.working_set_prompt_block(),
        ));
    }
}

fn merge_supplementary_prompt(
    extra: Option<String>,
    working_set_block: Option<String>,
) -> Option<String> {
    let extra = extra
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let working_set_block = working_set_block
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    match (extra, working_set_block) {
        (Some(extra), Some(working_set_block)) => {
            let mut merged = extra;
            merged.push_str("\n\n");
            merged.push_str(&working_set_block);
            Some(merged)
        }
        (Some(extra), None) => Some(extra),
        (None, Some(working_set_block)) => Some(working_set_block),
        (None, None) => None,
    }
}

fn normalize_turn_tokens(input: &str, response: &str, turn_tokens: PulseTokens) -> PulseTokens {
    if turn_tokens.is_zero() {
        PulseTokens {
            input: estimate_tokens(input),
            output: estimate_tokens(response),
            estimated: true,
            ..Default::default()
        }
    } else {
        turn_tokens
    }
}

fn estimate_token_count(messages: &[crate::types::ApiMessage]) -> usize {
    estimate_char_count(messages) / 4
}

fn estimate_char_count(messages: &[crate::types::ApiMessage]) -> usize {
    messages
        .iter()
        .map(|message| match &message.content {
            Content::Text(text) => message.role.len() + text.len(),
            Content::Blocks(blocks) => {
                message.role.len()
                    + blocks
                        .iter()
                        .map(|block| match block {
                            ContentBlock::Text { text, .. } => text.len(),
                            ContentBlock::ToolUse {
                                id, name, input, ..
                            } => id.len() + name.len() + input.to_string().len(),
                            ContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                ..
                            } => tool_use_id.len() + content.len(),
                            ContentBlock::Thinking {
                                thinking,
                                signature,
                            } => thinking.len() + signature.len(),
                            ContentBlock::ThinkingData { data } => data.len(),
                            ContentBlock::ServerToolUse { id, name, input } => {
                                id.len() + name.len() + input.to_string().len()
                            }
                            ContentBlock::WebSearchToolResult {
                                tool_use_id,
                                content,
                            } => tool_use_id.len() + content.to_string().len(),
                        })
                        .sum::<usize>()
            }
        })
        .sum()
}

pub(crate) fn screen_update(update: ConversationStreamUpdate) -> UiUpdate {
    match update {
        ConversationStreamUpdate::Delta(text) => UiUpdate::StreamDelta(text),
        ConversationStreamUpdate::BlockStart { index, block } => {
            UiUpdate::StreamBlockStart { index, block }
        }
        ConversationStreamUpdate::BlockDelta { index, delta } => {
            UiUpdate::StreamBlockDelta { index, delta }
        }
        ConversationStreamUpdate::BlockComplete { index } => {
            UiUpdate::StreamBlockComplete { index }
        }
        ConversationStreamUpdate::ToolApprovalRequest(request) => {
            UiUpdate::ToolApprovalRequest(request)
        }
        ConversationStreamUpdate::TranscriptLine(line) => UiUpdate::TranscriptLine(line),
        ConversationStreamUpdate::ServerMetadata(metadata) => UiUpdate::ServerMetadata(metadata),
        ConversationStreamUpdate::CommandSessionStarted {
            session_id,
            command,
        } => UiUpdate::CommandSessionStarted {
            session_id,
            command,
        },
        ConversationStreamUpdate::CommandSessionAttached { session_id, pid } => {
            UiUpdate::CommandSessionAttached { session_id, pid }
        }
        ConversationStreamUpdate::CommandSessionFinished { session_id } => {
            UiUpdate::CommandSessionFinished { session_id }
        }
        ConversationStreamUpdate::ContextCompacted {
            messages_before,
            messages_after,
            summary,
        } => UiUpdate::ContextCompacted {
            messages_before,
            messages_after,
            summary,
        },

        ConversationStreamUpdate::StreamError(msg) => UiUpdate::Error(msg),
    }
}

#[cfg(test)]
mod tests;
