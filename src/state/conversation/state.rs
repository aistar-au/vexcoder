use super::prompt_log::{PromptLog, RewriteCause};
use crate::api::ApiClient;
use crate::api::client::projection::Projection;
use crate::api::client::{ToolKind, is_readonly_tool, tool_kind};
use crate::config::{CompactionConfig, HookConfig, HttpHookConfig, SearchConfig};
use crate::mcp::McpRegistry;
use crate::runtime::ConfiguredSandbox;
use crate::runtime::UiUpdate;
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::session_task::now_millis;
use crate::runtime::task_document::{
    PulseEntry, PulseOutcome, TaskDocument, TaskDocumentCondenser, TaskInfo, TurnDocument,
};
use crate::runtime::task_state::{TaskStatus, WorkingSetRecord};
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::token_budget::TokenRatio;
use crate::runtime::{ModelBackendKind, TaskMutationSummary};
use crate::tools::ToolOperator;
#[cfg(test)]
use crate::tools::memory::Memory;
use crate::tools::memory::Room;
use crate::tools::operator::MOST_CHANGED;
use crate::types::{ApiMessage, Content, ContentBlock};
use crate::usage::PulseTokens;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use tokio::sync::{RwLock, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

/// Bytes of old files that `/undo` keeps. The last one is always kept.
const MOST_FOR_UNDO: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct UndoCheckpoint {
    pub tool_name: String,
    pub path: PathBuf,
    pub cleanup_path: Option<PathBuf>,
    pub previous_content: Option<Vec<u8>>,
}

use super::comparisons::{COMPARE, Comparisons};
use super::results::{HeldPages, NO_CHANGES, RoundResults, without_cursor};
use super::streaming::emit_stream_update;

pub struct ToolApprovalRequest {
    pub tool_name: String,
    pub input_preview: String,
    pub response_tx: oneshot::Sender<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PulseToolPolicy {
    #[default]
    Default,
    TestsOnlyMutations,
}

pub struct ConversationManager {
    pub(super) client: Arc<ApiClient>,
    pub(super) tool_operator: ToolOperator,
    pub(super) mcp_registry: Option<Arc<McpRegistry>>,
    pub(super) sandbox: ConfiguredSandbox,
    pub(super) hooks: Vec<HookConfig>,
    pub(super) http_hooks: Vec<HttpHookConfig>,
    pub(super) search_config: SearchConfig,
    pub(super) api_messages: Vec<ApiMessage>,
    pub(super) task_doc: Option<TaskDocument>,
    pub(super) condenser: TaskDocumentCondenser,
    pub(super) current_round_entry_start: usize,
    /// Reads of the pulse before this entry may be repeated: the model lost results.
    pub(super) progress_start: usize,
    pub(super) current_round_stream_block_count: usize,
    pub(super) tool_call_started_at: HashMap<String, UtcTimestamp>,
    pub(super) last_turn_tokens: PulseTokens,
    /// The texts of the runtime itself in this pulse.
    pub(super) own_texts: usize,
    /// What the reads of this task returned, by call.
    pub(super) read_pages: HeldPages,
    pub(super) comparisons: Comparisons,
    /// The results of the last round, as they were before any cut.
    pub(super) round: RoundResults,
    /// The memory for the results that are kept.
    pub(super) kept: Room,
    pub(super) undo_stack: Vec<UndoCheckpoint>,
    pub(super) max_undo_checkpoints: usize,
    pub(super) undo_enabled: bool,
    pub(super) compaction_config: CompactionConfig,
    pub(super) token_ratio: TokenRatio,
    /// Local count of the shortest prompt that the server refused.
    pub(super) refused_prompt: Option<usize>,
    pub(super) working_set: Option<WorkingSetRecord>,
    pub(super) prompt_log: PromptLog,
    /// The last request, for the private record of the next one.
    pub(super) last_prompt: Option<Arc<Projection>>,
    /// Of the pulse that runs now.
    pub(super) cancel: CancellationToken,
    /// Held for reading while a file tool has its thread. It cannot be stopped there.
    pub(super) file_tools: Arc<RwLock<()>>,
    #[cfg(test)]
    pub(super) mock_tool_operator_responses: Option<Arc<Mutex<HashMap<String, String>>>>,
}

impl ConversationManager {
    pub fn new(client: ApiClient, operator: ToolOperator) -> Self {
        Self::new_with_hooks(client, operator, Vec::new())
    }

    pub fn new_with_hooks(
        client: ApiClient,
        operator: ToolOperator,
        hooks: Vec<HookConfig>,
    ) -> Self {
        Self::new_with_hooks_full(client, operator, hooks, Vec::new())
    }

    pub fn new_with_hooks_full(
        client: ApiClient,
        operator: ToolOperator,
        hooks: Vec<HookConfig>,
        http_hooks: Vec<HttpHookConfig>,
    ) -> Self {
        Self {
            client: Arc::new(client),
            kept: operator.memory().none(),
            tool_operator: operator,
            mcp_registry: None,
            sandbox: ConfiguredSandbox::default(),
            hooks,
            http_hooks,
            search_config: SearchConfig::default(),
            api_messages: Vec::new(),
            task_doc: None,
            condenser: TaskDocumentCondenser::new(),
            current_round_entry_start: 0,
            progress_start: 0,
            current_round_stream_block_count: 0,
            tool_call_started_at: HashMap::new(),
            last_turn_tokens: PulseTokens::default(),
            own_texts: 0,
            read_pages: HeldPages::default(),
            comparisons: Comparisons::default(),
            round: RoundResults::default(),
            undo_stack: Vec::new(),
            max_undo_checkpoints: 20,
            undo_enabled: true,
            compaction_config: CompactionConfig::default(),
            token_ratio: TokenRatio::UNKNOWN,
            refused_prompt: None,
            working_set: None,
            prompt_log: PromptLog::default(),
            last_prompt: None,
            cancel: CancellationToken::new(),
            file_tools: Arc::default(),
            #[cfg(test)]
            mock_tool_operator_responses: None,
        }
    }

    pub fn new_with_hooks_and_mcp(
        client: ApiClient,
        operator: ToolOperator,
        hooks: Vec<HookConfig>,
        mcp_registry: Option<Arc<McpRegistry>>,
    ) -> Self {
        Self::new_with_hooks(client, operator, hooks).with_mcp_registry(mcp_registry)
    }

    pub fn new_with_hooks_and_sandbox(
        client: ApiClient,
        operator: ToolOperator,
        hooks: Vec<HookConfig>,
        sandbox: ConfiguredSandbox,
    ) -> Self {
        Self::new_with_hooks(client, operator, hooks).with_sandbox(sandbox)
    }

    pub fn with_sandbox(mut self, sandbox: ConfiguredSandbox) -> Self {
        self.sandbox = sandbox;
        self
    }

    pub fn with_max_undo_checkpoints(mut self, max: usize) -> Self {
        self.max_undo_checkpoints = max;
        self
    }

    pub fn with_undo_enabled(mut self, enabled: bool) -> Self {
        self.undo_enabled = enabled;
        self
    }

    pub fn is_undo_enabled(&self) -> bool {
        self.undo_enabled
    }

    pub fn with_mcp_registry(mut self, mcp_registry: Option<Arc<McpRegistry>>) -> Self {
        self.mcp_registry = mcp_registry;
        self
    }

    pub fn with_search_config(mut self, search_config: SearchConfig) -> Self {
        self.search_config = search_config;
        self
    }

    pub fn with_compaction_config(mut self, config: CompactionConfig) -> Self {
        self.compaction_config = config;
        self
    }

    pub async fn shutdown_resources(&mut self) {
        if let Some(mcp_registry) = self.mcp_registry.take() {
            mcp_registry.shutdown().await;
        }
    }

    #[cfg(test)]
    pub fn new_mock(client: ApiClient, tool_operator_responses: HashMap<String, String>) -> Self {
        Self {
            client: Arc::new(client),
            kept: Memory::default().none(),
            tool_operator: ToolOperator::new(std::env::temp_dir()),
            mcp_registry: None,
            sandbox: ConfiguredSandbox::default(),
            hooks: Vec::new(),
            http_hooks: Vec::new(),
            search_config: SearchConfig::default(),
            api_messages: Vec::new(),
            task_doc: None,
            condenser: TaskDocumentCondenser::new(),
            current_round_entry_start: 0,
            progress_start: 0,
            current_round_stream_block_count: 0,
            tool_call_started_at: HashMap::new(),
            last_turn_tokens: PulseTokens::default(),
            own_texts: 0,
            read_pages: HeldPages::default(),
            comparisons: Comparisons::default(),
            round: RoundResults::default(),
            undo_stack: Vec::new(),
            max_undo_checkpoints: 20,
            undo_enabled: true,
            compaction_config: CompactionConfig::default(),
            token_ratio: TokenRatio::UNKNOWN,
            refused_prompt: None,
            working_set: None,
            prompt_log: PromptLog::default(),
            last_prompt: None,
            cancel: CancellationToken::new(),
            file_tools: Arc::default(),
            mock_tool_operator_responses: Some(Arc::new(Mutex::new(tool_operator_responses))),
        }
    }

    pub fn push_user_message(&mut self, input: String, cache_hint: Option<String>) {
        self.api_messages.push(ApiMessage {
            role: "user".to_string(),
            content: Content::Text(input),
            cache_hint,
        });
    }

    pub(super) fn shared_prefix_cache_hint(
        &self,
        shared_prefix_context: Option<&str>,
    ) -> Option<String> {
        shared_prefix_context
            .map(str::trim)
            .filter(|context| !context.is_empty())
            .and_then(|context| self.client.shared_prefix_fingerprint(context))
    }

    pub fn messages_for_api(&self) -> Vec<ApiMessage> {
        self.api_messages.clone()
    }

    pub fn clear_messages(&mut self) {
        let all = 0..self.api_messages.len();
        self.rewrite_history(RewriteCause::SessionReset, all, |this| {
            this.api_messages.clear();
        });
        self.task_doc = None;
        self.current_round_entry_start = 0;
        self.progress_start = 0;
        self.current_round_stream_block_count = 0;
        self.tool_call_started_at.clear();
        self.last_turn_tokens = PulseTokens::default();
        self.forget_pages();
        self.working_set = None;
        self.client.set_supplementary_system_prompt(None);
    }

    pub fn seed_from_working_set(&mut self, record: WorkingSetRecord) {
        self.clear_messages();
        let block = record.as_prompt_block();
        self.working_set = Some(record);
        self.client.set_supplementary_system_prompt(Some(block));
    }

    pub(crate) fn working_set_prompt_block(&self) -> Option<String> {
        self.working_set
            .as_ref()
            .map(WorkingSetRecord::as_prompt_block)
    }

    pub fn model_name(&self) -> String {
        self.client.model_name()
    }

    pub fn set_model_name(&mut self, name: impl Into<String>) {
        self.client.set_model_name(name);
        // Both were learned from the model before.
        self.token_ratio = TokenRatio::UNKNOWN;
        self.refused_prompt = None;
    }

    pub fn client(&self) -> Arc<ApiClient> {
        Arc::clone(&self.client)
    }

    pub fn take_last_turn_tokens(&mut self) -> PulseTokens {
        std::mem::take(&mut self.last_turn_tokens)
    }

    pub fn current_turn_has_successful_mutation(&self) -> bool {
        let Some(doc) = &self.task_doc else {
            return false;
        };
        use crate::runtime::task_document::PulseEntry;
        let entries: &[PulseEntry] = if let Some(active) = &doc.active_pulse {
            &active.entries
        } else if let Some(last) = doc.completed_turns.last() {
            &last.entries
        } else {
            return false;
        };
        let mut mutating_tool_ids = std::collections::BTreeSet::new();
        for entry in entries {
            if let PulseEntry::ToolCall { id, name, .. } = entry
                && is_turn_mutation_tool(name)
            {
                mutating_tool_ids.insert(id.as_str());
            }
        }
        if mutating_tool_ids.is_empty() {
            return false;
        }
        entries.iter().any(|entry| {
            matches!(
                entry,
                PulseEntry::ToolResult { tool_call_id, is_error, .. }
                    if !is_error && mutating_tool_ids.contains(tool_call_id.as_str())
            )
        })
    }

    pub fn task_doc(&self) -> Option<&TaskDocument> {
        self.task_doc.as_ref()
    }

    pub(super) fn ensure_task_doc(&mut self) {
        if self.task_doc.is_some() {
            return;
        }
        let model_backend = if self.client.is_local_endpoint() {
            ModelBackendKind::LocalRuntime
        } else {
            ModelBackendKind::ApiServer
        };
        let now = now_millis();
        let info = TaskInfo {
            id: uuid::Uuid::new_v4().to_string(),
            status: TaskStatus::Ready,
            parent_task_id: None,
            agent_id: None,
            worktree_path: None,
            branch_name: None,
            instructions_path: None,
            model_name: self.client.model_name(),
            model_backend,
            model_url: String::new(),
            started_at_ms: Some(now),
            updated_at_ms: now,
            last_heartbeat_ms: None,
            active_grants: std::collections::HashMap::new(),
            next_step_id: 0,
        };
        self.task_doc = Some(self.condenser.begin_task(info));
    }

    pub(super) fn begin_turn_doc(
        &mut self,
        input: String,
        tool_policy: crate::state::PulseToolPolicy,
    ) {
        if let Some(doc) = self.task_doc.as_mut() {
            let now = now_millis();
            self.condenser.begin_turn(doc, input, now, tool_policy);
        }
        self.progress_start = 0;
        self.current_round_stream_block_count = 0;
        self.tool_call_started_at.clear();
    }

    pub(super) fn finish_turn_doc(&mut self, outcome: PulseOutcome, tokens: PulseTokens) {
        if let Some(doc) = self.task_doc.as_mut() {
            let now = now_millis();
            self.condenser.finish_turn(doc, outcome, tokens, now);
        }
        // Only an accepted answer proves that the model got a part, and there is none to come.
        self.tool_operator.reads().drop_offered();
        // A result that did not get into the history leaves no cursor. One that did is sent with the
        // next request, and its cursor is good after that.
        self.follow_history();
        self.tool_call_started_at.clear();
    }

    /// Ends the pulse with this error, which the surfaces get too.
    pub(super) fn fail(
        &mut self,
        error: impl Into<anyhow::Error>,
        tokens: PulseTokens,
    ) -> anyhow::Error {
        let error = error.into();
        let message = error.to_string();
        self.finish_turn_doc(PulseOutcome::Failed { message }, tokens);
        error
    }

    fn last_pulse(&self) -> Option<&TurnDocument> {
        self.task_doc
            .as_ref()
            .and_then(|doc| doc.completed_turns.last())
    }

    /// How the last pulse ended.
    pub(crate) fn last_outcome(&self) -> PulseOutcome {
        self.last_pulse()
            .map_or(PulseOutcome::Completed, |pulse| pulse.outcome.clone())
    }

    pub(crate) fn last_changed_files(&self) -> Vec<String> {
        self.last_pulse()
            .map_or_else(Vec::new, |pulse| pulse.changed_files.clone())
    }

    /// Runs a pulse until it ends or is cancelled, and records either.
    pub(crate) async fn run_pulse(
        &mut self,
        input: String,
        updates: &mpsc::UnboundedSender<UiUpdate>,
        policy: PulseToolPolicy,
        shared_prefix: Option<String>,
        cancel: CancellationToken,
    ) -> Option<anyhow::Result<String>> {
        let file_tools = Arc::clone(&self.file_tools);
        self.cancel = cancel.clone();
        // The pulse is asked first, so it records what has ended before the cancel stops it.
        let result = tokio::select! {
            biased;
            result = self.send_message_with_policy(input, Some(updates), policy, shared_prefix) => Some(result),
            _ = async {
                cancel.cancelled().await;
                let _ended = file_tools.write().await;
            } => None,
        };
        self.cancel = CancellationToken::new();
        if result.is_none() {
            self.abandon(PulseOutcome::Cancelled, Some(updates));
        }
        result
    }

    /// A cancelled pulse goes no further than this: it waits here until `run_pulse` drops it.
    pub(super) async fn unless_cancelled(&self) {
        if self.cancel.is_cancelled() {
            std::future::pending().await
        }
    }

    /// Records the end of a pulse whose worker is gone.
    pub(crate) fn abandon_pulse(&mut self, outcome: PulseOutcome) {
        self.cancel = CancellationToken::new();
        self.abandon(outcome, None);
    }

    /// Recover the unfinished round before moving its entries to completed turns.
    fn abandon(
        &mut self,
        outcome: PulseOutcome,
        updates: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) {
        use super::history::{resolve_history_limits, truncate_for_history};
        use crate::runtime::task_document::PulseEntry;
        use crate::state::ToolStatus;

        let Some(active) = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
        else {
            return;
        };
        let reason = if matches!(outcome, PulseOutcome::Cancelled) {
            "Cancelled"
        } else {
            "Worker failed"
        };
        let open_calls: Vec<_> = active
            .entries
            .iter()
            .filter_map(|entry| match entry {
                PulseEntry::ToolCall {
                    id,
                    status:
                        ToolStatus::Pending | ToolStatus::WaitingApproval | ToolStatus::Executing,
                    ..
                } => Some(id.clone()),
                _ => None,
            })
            .collect();
        let entries = active
            .entries
            .get(self.current_round_entry_start..)
            .unwrap_or_default();
        let limit =
            resolve_history_limits(self.client.is_local_endpoint()).max_tool_result_history_chars;
        let reply_for = |id: &str| {
            // Stop at this call's start. Never reuse a result from an older call.
            let latest = entries.iter().rev().find(|entry| match entry {
                PulseEntry::ToolResult { tool_call_id, .. } => tool_call_id == id,
                PulseEntry::ToolCall { id: call_id, .. } => call_id == id,
                _ => false,
            });
            match latest {
                Some(PulseEntry::ToolResult {
                    output, is_error, ..
                }) => {
                    let read = (!is_error).then(|| self.text_of_read(id)).flatten();
                    let text = read.unwrap_or_else(|| truncate_for_history(output, limit));
                    (text, *is_error)
                }
                Some(PulseEntry::ToolCall {
                    status: ToolStatus::Pending | ToolStatus::WaitingApproval,
                    ..
                }) => (format!("{reason} before execution"), true),
                _ => (
                    format!(
                        "{reason} during execution, outcome unknown. Verify effects before retrying."
                    ),
                    true,
                ),
            }
        };
        if let Some(last) = self.api_messages.last()
            && last.role == "assistant"
        {
            let reply = match &last.content {
                Content::Blocks(blocks) => {
                    let mut answers = Vec::new();
                    for block in blocks {
                        if let ContentBlock::ToolUse { id, .. } = block {
                            let (content, is_error) = reply_for(id);
                            answers.push(ContentBlock::ToolResult {
                                tool_use_id: id.clone(),
                                content,
                                is_error,
                            });
                        }
                    }
                    (!answers.is_empty()).then_some(Content::Blocks(answers))
                }
                Content::Text(_) => {
                    // Written calls have no IDs in history. Use this round's recorded
                    // starts in order and never interpret assistant prose as a call.
                    let mut answers = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    for entry in entries {
                        if let PulseEntry::ToolCall { id, name, .. } = entry
                            && seen.insert(id)
                        {
                            let (output, is_error) = reply_for(id);
                            let kind = if is_error {
                                "tool_error"
                            } else {
                                "tool_result"
                            };
                            answers.push(truncate_for_history(
                                &format!("{kind} {name}:\n{output}"),
                                limit,
                            ));
                        }
                    }
                    (!answers.is_empty()).then(|| Content::Text(answers.join("\n\n")))
                }
            };
            if let Some(content) = reply {
                self.api_messages.push(ApiMessage {
                    role: "user".to_string(),
                    content,
                    cache_hint: None,
                });
            }
        }
        if matches!(outcome, PulseOutcome::Cancelled) {
            for id in open_calls {
                self.set_tool_call_status(&id, ToolStatus::Cancelled, updates);
            }
        }
        self.finish_turn_doc(outcome, PulseTokens::default());
    }

    pub(super) fn apply_doc_delta(&mut self, signal: RuntimeSignal) -> TaskMutationSummary {
        if let Some(doc) = self.task_doc.as_mut() {
            self.condenser.apply_runtime_signal(doc, signal)
        } else {
            TaskMutationSummary::default()
        }
    }

    /// Applies a signal to the task document and sends the same signal to the surface.
    pub(super) fn publish(
        &mut self,
        signal: RuntimeSignal,
        updates: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) {
        if updates.is_some() {
            let signal = Box::new(signal.clone());
            emit_stream_update(updates, UiUpdate::Signal(signal));
        }
        self.apply_doc_delta(signal);
    }

    pub(super) fn advance_round_start(&mut self) {
        self.current_round_entry_start = self
            .task_doc
            .as_ref()
            .and_then(|d| d.active_pulse.as_ref())
            .map(|t| t.entries.len())
            .unwrap_or(0);
        self.current_round_stream_block_count = 0;
    }

    pub fn push_undo_checkpoint(&mut self, checkpoint: UndoCheckpoint) {
        if self.max_undo_checkpoints == 0 {
            return;
        }
        if self.undo_stack.len() >= self.max_undo_checkpoints {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(checkpoint);
        let size = |point: &UndoCheckpoint| point.previous_content.as_ref().map_or(0, Vec::len);
        while self.undo_stack.len() > 1
            && self.undo_stack.iter().map(size).sum::<usize>() > MOST_FOR_UNDO
        {
            self.undo_stack.remove(0);
        }
    }

    pub fn pop_undo_checkpoint(&mut self) -> Option<UndoCheckpoint> {
        self.undo_stack.pop()
    }

    pub fn undo_stack_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Called when results leave the prompt. The model may read them again: that is no repeat.
    pub(super) fn results_left_the_prompt(&mut self) {
        self.progress_start = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
            .map_or(0, |pulse| pulse.entries.len());
    }

    /// True when a call of this round has a result that the same call did not have
    /// before in this pulse. A read is compared only with reads since results last left the
    /// prompt. Reads the document and compares whole entries. Call IDs, times and durations
    /// take no part.
    pub(super) fn round_made_progress(&self) -> bool {
        let Some(pulse) = self
            .task_doc
            .as_ref()
            .and_then(|doc| doc.active_pulse.as_ref())
        else {
            return true;
        };
        let start = self.current_round_entry_start.min(pulse.entries.len());
        let result_after = |position: usize, id: &str| {
            pulse.entries[position..]
                .iter()
                .find_map(|entry| match entry {
                    PulseEntry::ToolResult {
                        tool_call_id,
                        output,
                        is_error,
                        ..
                    } if tool_call_id == id => Some((output, is_error)),
                    _ => None,
                })
        };
        let calls = |from: usize, to: usize| {
            pulse.entries[from..to].iter().enumerate().filter_map(
                move |(offset, entry)| match entry {
                    PulseEntry::ToolCall {
                        id, name, input, ..
                    } => Some((from + offset, id, name, input)),
                    _ => None,
                },
            )
        };
        calls(start, pulse.entries.len()).any(|(position, id, name, input)| {
            let result = result_after(position, id);
            let from = match is_readonly_tool(name) {
                true => self.progress_start.min(position),
                false => 0,
            };
            !calls(from, position).any(|(earlier, old_id, old_name, old_input)| {
                old_name == name
                    && old_input == input
                    && same_result(name, result_after(earlier, old_id), result)
            })
        })
    }

    pub fn capture_undo_snapshot(
        &self,
        tool_name: &str,
        input: &serde_json::Value,
    ) -> Option<UndoCheckpoint> {
        let (path_str, cleanup_path_str) = match tool_name {
            "write_file" | "apply_patch" | "edit_file" => (
                ["path", "file_path", "file"]
                    .iter()
                    .find_map(|k| input.get(*k).and_then(|v| v.as_str())),
                None,
            ),
            "rename_file" => (
                ["old_path", "from", "source_path"]
                    .iter()
                    .find_map(|k| input.get(*k).and_then(|v| v.as_str())),
                ["new_path", "to", "dest_path"]
                    .iter()
                    .find_map(|k| input.get(*k).and_then(|v| v.as_str())),
            ),
            _ => return None,
        };
        let path_str = path_str?;
        let abs = self.tool_operator.working_dir().join(path_str);
        let cleanup_path =
            cleanup_path_str.map(|value| self.tool_operator.working_dir().join(value));
        // Without its text such a file cannot be brought back, and no text means that it was not there.
        if std::fs::metadata(&abs).is_ok_and(|data| data.len() > MOST_CHANGED as u64) {
            return None;
        }
        let previous = std::fs::read(&abs).ok();
        Some(UndoCheckpoint {
            tool_name: tool_name.to_string(),
            path: abs,
            cleanup_path,
            previous_content: previous,
        })
    }
}

type ToolOutput<'a> = Option<(&'a String, &'a bool)>;

/// The next cursor of a read has the name of its own call. A read whose text is in the prompt
/// already brings nothing, however that is said.
fn same_result(tool: &str, old: ToolOutput<'_>, new: ToolOutput<'_>) -> bool {
    match (old, new) {
        (Some((_, false)), Some((new, false)))
            if tool == "read_file" && new.starts_with(NO_CHANGES) =>
        {
            true
        }
        (Some((old, false)), Some((new, false))) if matches!(tool, "read_file" | COMPARE) => {
            without_cursor(old) == without_cursor(new)
        }
        _ => old == new,
    }
}

fn is_turn_mutation_tool(name: &str) -> bool {
    matches!(tool_kind(name), Some(ToolKind::Write | ToolKind::Patch))
}
