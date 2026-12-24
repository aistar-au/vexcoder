use crate::runtime::{EditLoop, PulseError, PulseOutcome, RuntimeSignal, UiUpdate};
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

pub(crate) struct EditTurnResult {
    pub patch_applied: bool,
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
                "runtime error: start_pulse requires active Tokio runtime"
                    .to_string()
                    .into(),
            ));
            return;
        }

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
            let (delta_tx, mut delta_rx) = mpsc::unbounded_channel::<ConversationStreamUpdate>();
            let conversation_for_send = Arc::clone(&conversation);
            let shared_prefix_context_for_send = shared_prefix_context.clone();

            let send_handle = tokio::spawn(async move {
                let mut mgr = conversation_for_send.lock().await;
                let result = mgr
                    .send_message_with_policy(
                        input,
                        Some(&delta_tx),
                        turn_tool_policy,
                        shared_prefix_context_for_send,
                    )
                    .await;
                let turn_tokens = mgr.take_last_turn_tokens();
                (result, turn_tokens, mgr.last_outcome())
            });

            let mut open_text_blocks = std::collections::BTreeSet::new();
            let mut open_blocks = std::collections::BTreeSet::new();

            loop {
                tokio::select! {
                    _ = turn_cancel.cancelled() => {
                        send_handle.abort();
                        break;
                    }
                    update = delta_rx.recv() => {
                        match update {
                            Some(update) => forward_conversation_update(update, &mut open_text_blocks, &mut open_blocks, &tx),
                            None => break,
                        }
                    }
                }
            }

            // An abort can race a worker that has already committed its answer.
            // The join result decides which outcome and usage to publish.
            let send_result = send_handle.await;
            if send_result.is_ok() {
                while let Ok(update) = delta_rx.try_recv() {
                    forward_conversation_update(
                        update,
                        &mut open_text_blocks,
                        &mut open_blocks,
                        &tx,
                    );
                }
                for index in open_blocks {
                    let signal = Box::new(RuntimeSignal::TranscriptBlockComplete { index });
                    let _ = tx.send(UiUpdate::Signal(signal));
                }
                for index in open_text_blocks {
                    let _ = tx.send(UiUpdate::StreamBlockComplete { index });
                }
            }

            if let Err(error) = &send_result {
                let outcome = if error.is_cancelled() {
                    PulseOutcome::Cancelled
                } else {
                    PulseOutcome::Failed {
                        message: error.to_string(),
                    }
                };
                conversation.lock().await.abandon_pulse(outcome);
            }

            set_runtime_prompt(&conversation, None).await;
            let changed_files = conversation.lock().await.last_changed_files();
            let failed = |mut error: PulseError| {
                error.changed_files = changed_files.clone();
                UiUpdate::Error(error)
            };

            match send_result {
                Ok((Ok(response_text), turn_tokens, outcome)) => {
                    let recorded =
                        normalize_turn_tokens(&input_for_estimate, &response_text, turn_tokens);
                    if let Ok(mut tokens) = session_tokens.lock() {
                        tokens.record_pulse(recorded);
                    }
                    let _ = tx.send(UiUpdate::PulseComplete {
                        outcome,
                        tokens: recorded,
                        changed_files,
                    });
                }
                Ok((Err(e), ..)) => {
                    let _ = tx.send(failed(e.into()));
                }
                Err(e) => {
                    if e.is_cancelled() {
                        let _ = tx.send(UiUpdate::PulseComplete {
                            outcome: PulseOutcome::Cancelled,
                            tokens: PulseTokens::default(),
                            changed_files,
                        });
                    } else {
                        let _ = tx.send(failed(e.to_string().into()));
                    }
                }
            }
        });
    }

    pub fn start_edit_loop(&mut self, mut edit_loop: EditLoop, instruction: String) {
        if tokio::runtime::Handle::try_current().is_err() {
            let _ = self.update_tx.send(UiUpdate::Error(
                "runtime error: start_edit_loop requires active Tokio runtime"
                    .to_string()
                    .into(),
            ));
            return;
        }

        let loop_cancel = self.cancel.child_token();
        let tx = self.update_tx.clone();
        let mut loop_ctx = self.clone();
        let system_prompt = match edit_loop.profile.system_prompt_text() {
            Ok(text) => text.to_string(),
            Err(e) => {
                let _ = self.update_tx.send(UiUpdate::Error(
                    format!("edit loop profile error: {e}").into(),
                ));
                return;
            }
        };

        set_runtime_prompt_now(&self.conversation, Some(system_prompt.clone()));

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
                    let _ = tx.send(UiUpdate::Error(err.into()));
                }
            }
        });
    }

    pub(crate) async fn drive_edit_turn(&self, input: String) -> anyhow::Result<EditTurnResult> {
        let (delta_tx, mut delta_rx) = mpsc::unbounded_channel::<ConversationStreamUpdate>();
        let conversation = Arc::clone(&self.conversation);
        let tx = self.update_tx.clone();

        let send_handle = tokio::spawn(async move {
            let mut mgr = conversation.lock().await;
            let result = mgr
                .send_message_with_policy(input, Some(&delta_tx), PulseToolPolicy::Default, None)
                .await;
            let patch_applied = mgr.current_turn_has_successful_mutation();
            (result, patch_applied)
        });

        let mut open_text_blocks = std::collections::BTreeSet::new();
        let mut open_blocks = std::collections::BTreeSet::new();
        while let Some(update) = delta_rx.recv().await {
            forward_conversation_update(update, &mut open_text_blocks, &mut open_blocks, &tx);
        }

        for index in open_blocks {
            let signal = Box::new(RuntimeSignal::TranscriptBlockComplete { index });
            let _ = tx.send(UiUpdate::Signal(signal));
        }
        for index in open_text_blocks {
            let _ = tx.send(UiUpdate::StreamBlockComplete { index });
        }

        match send_handle.await {
            Ok((Ok(_response_text), patch_applied)) => Ok(EditTurnResult { patch_applied }),
            Ok((Err(e), _)) => Err(e),
            Err(e) => Err(anyhow::anyhow!("edit pulse task failed: {e}")),
        }
    }

    pub fn set_model_name(&self, name: String) -> Result<(), &'static str> {
        let mut conversation = self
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

    pub fn turn_cancellation_token(&self) -> CancellationToken {
        self.cancel.child_token()
    }

    pub fn emit_turn_complete(&self, outcome: PulseOutcome) {
        let _ = self.update_tx.send(UiUpdate::PulseComplete {
            outcome,
            tokens: PulseTokens::default(),
            changed_files: Vec::new(),
        });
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
        let signal = Box::new(RuntimeSignal::TranscriptLine { line: line.clone() });
        let _ = self.update_tx.send(UiUpdate::Signal(signal));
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

fn set_runtime_prompt_now(
    conversation: &Arc<Mutex<ConversationManager>>,
    supplementary_system_prompt: Option<String>,
) {
    if let Ok(manager) = conversation.try_lock() {
        let working_set_block = manager.working_set_prompt_block();
        manager
            .client()
            .set_supplementary_system_prompt(merge_supplementary_prompt(
                supplementary_system_prompt,
                working_set_block,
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

/// Passes text on as it is. Calls written in it were already taken out at the ingress.
fn forward_conversation_update(
    update: ConversationStreamUpdate,
    open_text_blocks: &mut std::collections::BTreeSet<usize>,
    open_blocks: &mut std::collections::BTreeSet<usize>,
    tx: &mpsc::UnboundedSender<UiUpdate>,
) {
    match update {
        ConversationStreamUpdate::Signal(signal) => {
            match &*signal {
                RuntimeSignal::TranscriptBlockStart {
                    index,
                    block: StreamBlock::Thinking { .. } | StreamBlock::FinalText { .. },
                } => {
                    open_blocks.insert(*index);
                }
                RuntimeSignal::TranscriptBlockComplete { index }
                | RuntimeSignal::TranscriptBlockPhaseUpdated {
                    index,
                    streaming: false,
                    ..
                } => {
                    open_blocks.remove(index);
                }
                _ => {}
            }
            let _ = tx.send(UiUpdate::Signal(signal));
        }
        ConversationStreamUpdate::Delta(text) => {
            let _ = tx.send(UiUpdate::StreamDelta(text));
        }
        ConversationStreamUpdate::BlockStart { index, mut block } => {
            let text = match &mut block {
                StreamBlock::Thinking { content, .. } | StreamBlock::FinalText { content } => {
                    open_text_blocks.insert(index);
                    std::mem::take(content)
                }
                _ => String::new(),
            };
            let _ = tx.send(UiUpdate::StreamBlockStart { index, block });
            if !text.is_empty() {
                let _ = tx.send(UiUpdate::StreamBlockDelta { index, delta: text });
            }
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
            open_text_blocks.remove(&index);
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
    }
}

#[cfg(test)]
mod tests;
