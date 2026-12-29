use crate::runtime::{EditLoop, PulseOutcome, UiUpdate};
use crate::state::{ConversationManager, ConversationStreamUpdate, PulseToolPolicy, StreamBlock};
use crate::types::{Content, ContentBlock};
use crate::usage::{PulseTokens, SessionTokens, estimate_tokens};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::{Mutex, mpsc};
use tokio_util::sync::CancellationToken;

pub struct RuntimeContext {
    conversation: Arc<Mutex<ConversationManager>>,
    update_tx: mpsc::UnboundedSender<UiUpdate>,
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
    pub round_limit: Option<u32>,
}

impl Clone for RuntimeContext {
    fn clone(&self) -> Self {
        Self {
            conversation: Arc::clone(&self.conversation),
            update_tx: self.update_tx.clone(),
            cancel: self.cancel.clone(),
            session_tokens: Arc::clone(&self.session_tokens),
        }
    }
}

impl RuntimeContext {
    pub fn new(
        conversation: ConversationManager,
        update_tx: mpsc::UnboundedSender<UiUpdate>,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            conversation: Arc::new(Mutex::new(conversation)),
            update_tx,
            cancel,
            session_tokens: Arc::new(StdMutex::new(SessionTokens::default())),
        }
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
            let _ = self.update_tx.send(UiUpdate::Error(
                "runtime error: start_pulse requires active Tokio runtime".to_string(),
            ));
            return;
        }

        let supervisor = self.clone();
        let turn_cancel = self.cancel.child_token();
        let tx = self.update_tx.clone();
        let conversation = Arc::clone(&self.conversation);
        let session_tokens = Arc::clone(&self.session_tokens);
        let input_for_estimate = input.clone();
        let shared_prefix_context = shared_prefix_context
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        tokio::spawn(async move {
            set_runtime_prompt(&conversation, supplementary_system_prompt).await;
            let (delta_tx, delta_rx) = mpsc::unbounded_channel::<ConversationStreamUpdate>();
            let mut mgr = Arc::clone(&conversation).lock_owned().await;
            let files = mgr.set_cancel(turn_cancel.clone());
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
                .supervise_turn(worker, &turn_cancel, files, delta_tx, delta_rx)
                .await;
            set_runtime_prompt(&conversation, None).await;

            match send_result {
                Ok((Ok(response_text), turn_tokens, limit)) => {
                    let recorded =
                        normalize_turn_tokens(&input_for_estimate, &response_text, turn_tokens);
                    if let Ok(mut tokens) = session_tokens.lock() {
                        tokens.record_pulse(recorded);
                    }
                    let update = match limit {
                        Some(max_turns) => UiUpdate::PulseLimitReached { max_turns },
                        None => UiUpdate::PulseComplete,
                    };
                    let _ = tx.send(update);
                }
                Ok((Err(error), ..)) => {
                    let update = match error.downcast::<crate::state::StreamFailure>() {
                        Ok(failure) => UiUpdate::StreamError {
                            code: failure.code,
                            message: failure.message,
                        },
                        Err(other) => UiUpdate::Error(other.to_string()),
                    };
                    let _ = tx.send(update);
                }
                Err(e) => {
                    if e.is_cancelled() {
                        let _ = tx.send(UiUpdate::PulseCancelled);
                    } else {
                        let _ = tx.send(UiUpdate::Error(e.to_string()));
                    }
                }
            }
        });
    }

    async fn supervise_turn<T>(
        &self,
        mut worker: tokio::task::JoinHandle<T>,
        turn_cancel: &CancellationToken,
        files: Arc<tokio::sync::RwLock<()>>,
        delta_tx: mpsc::UnboundedSender<ConversationStreamUpdate>,
        mut delta_rx: mpsc::UnboundedReceiver<ConversationStreamUpdate>,
    ) -> Result<T, tokio::task::JoinError> {
        // A started file operation must return its result first. A queued one
        // observes the same token and can stop before its thread starts.
        let stop = async {
            turn_cancel.cancelled().await;
            files.write().await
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
            forward_conversation_update(update, &self.update_tx);
        };
        let send_result = loop {
            tokio::select! {
                result = &mut worker => break result,
                _ = &mut stop => {
                    worker.abort();
                    break worker.await;
                }
                Some(update) = delta_rx.recv() => forward(update),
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
            forward(update);
        }
        for index in open {
            let _ = self.update_tx.send(UiUpdate::StreamBlockComplete { index });
        }

        send_result
    }

    pub fn start_edit_loop(&mut self, mut edit_loop: EditLoop, instruction: String) {
        if tokio::runtime::Handle::try_current().is_err() {
            let _ = self.update_tx.send(UiUpdate::Error(
                "runtime error: start_edit_loop requires active Tokio runtime".to_string(),
            ));
            return;
        }

        let loop_cancel = self.cancel.child_token();
        let tx = self.update_tx.clone();
        let mut loop_ctx = self.clone();
        let system_prompt = match edit_loop.profile.system_prompt_text() {
            Ok(text) => text.to_string(),
            Err(e) => {
                let _ = self
                    .update_tx
                    .send(UiUpdate::Error(format!("edit loop profile error: {e}")));
                return;
            }
        };

        set_edit_prompt_now(&self.conversation, system_prompt);

        tokio::spawn(async move {
            let result = edit_loop
                .run(instruction, &mut loop_ctx, &loop_cancel)
                .await;

            set_runtime_prompt(&loop_ctx.conversation, None).await;

            match result {
                Ok(outcome) => {
                    let _ = tx.send(UiUpdate::EditLoopComplete {
                        outcome,
                        last_validation_result: edit_loop.last_validation_result().cloned(),
                    });
                }
                Err(err) => {
                    let _ = tx.send(UiUpdate::Error(err.to_string()));
                }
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
        let files = mgr.set_cancel(cancel.clone());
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
                mgr.pulse_limit(),
            )
        });

        match self
            .supervise_turn(send_handle, cancel, files, delta_tx, delta_rx)
            .await
        {
            Ok((result, ledger, checks, usage, round_limit)) => {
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
                    round_limit,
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

    pub fn emit_turn_complete(&self) {
        let _ = self.update_tx.send(UiUpdate::PulseComplete);
    }

    pub fn emit_command_session_attached(&self, session_id: u64, pid: Option<u32>) {
        let _ = self
            .update_tx
            .send(UiUpdate::CommandSessionAttached { session_id, pid });
    }

    pub fn emit_command_session_finished(&self, session_id: u64) {
        let _ = self
            .update_tx
            .send(UiUpdate::CommandSessionFinished { session_id });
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

    pub fn emit_transcript_line(&self, line: String) {
        let _ = self.update_tx.send(UiUpdate::TranscriptLine(line));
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

async fn set_runtime_prompt(
    conversation: &Arc<Mutex<ConversationManager>>,
    supplementary_system_prompt: Option<String>,
) {
    let (client, working_set_block) = {
        let manager = conversation.lock().await;
        (manager.client(), manager.working_set_prompt_block())
    };
    client.set_supplementary_system_prompt(merge_supplementary_prompt(
        supplementary_system_prompt,
        working_set_block,
    ));
}

fn set_edit_prompt_now(conversation: &Arc<Mutex<ConversationManager>>, coding_prompt: String) {
    if let Ok(manager) = conversation.try_lock() {
        let client = manager.client();
        let working_set_block = manager.working_set_prompt_block();
        // Keep the same compact prompt and context on both pulse routes.
        let extra = if client.uses_compact_prompt() {
            None
        } else {
            Some(coding_prompt)
        };
        client
            .set_supplementary_system_prompt(merge_supplementary_prompt(extra, working_set_block));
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

pub(crate) fn forward_conversation_update(
    update: ConversationStreamUpdate,
    tx: &mpsc::UnboundedSender<UiUpdate>,
) {
    match update {
        ConversationStreamUpdate::Delta(text) => {
            let _ = tx.send(UiUpdate::StreamDelta(text));
        }
        ConversationStreamUpdate::BlockStart { index, block } => {
            let _ = tx.send(UiUpdate::StreamBlockStart { index, block });
        }
        ConversationStreamUpdate::BlockDelta { index, delta } => {
            let _ = tx.send(UiUpdate::StreamBlockDelta { index, delta });
        }
        ConversationStreamUpdate::ToolCallArgumentsUpdated {
            tool_call_id,
            tool_name,
            arguments,
        } => {
            let _ = tx.send(UiUpdate::ToolCallArgumentsUpdated {
                tool_call_id,
                tool_name,
                arguments,
            });
        }
        ConversationStreamUpdate::BlockComplete { index } => {
            let _ = tx.send(UiUpdate::StreamBlockComplete { index });
        }
        ConversationStreamUpdate::ToolApprovalRequest(request) => {
            let _ = tx.send(UiUpdate::ToolApprovalRequest(request));
        }
        ConversationStreamUpdate::TranscriptLine(line) => {
            let _ = tx.send(UiUpdate::TranscriptLine(line));
        }
        ConversationStreamUpdate::ServerMetadata(metadata) => {
            let _ = tx.send(UiUpdate::ServerMetadata(metadata));
        }
        ConversationStreamUpdate::CommandSessionStarted {
            session_id,
            command,
        } => {
            let _ = tx.send(UiUpdate::CommandSessionStarted {
                session_id,
                command,
            });
        }
        ConversationStreamUpdate::CommandSessionAttached { session_id, pid } => {
            let _ = tx.send(UiUpdate::CommandSessionAttached { session_id, pid });
        }
        ConversationStreamUpdate::CommandSessionFinished { session_id } => {
            let _ = tx.send(UiUpdate::CommandSessionFinished { session_id });
        }
        ConversationStreamUpdate::ContextCompacted {
            messages_before,
            messages_after,
            summary,
        } => {
            let _ = tx.send(UiUpdate::ContextCompacted {
                messages_before,
                messages_after,
                summary,
            });
        }

        ConversationStreamUpdate::StreamError(msg) => {
            let _ = tx.send(UiUpdate::Error(msg));
        }
    }
}

#[cfg(test)]
mod tests;
