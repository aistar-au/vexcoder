use crate::api::ApiClient;
use crate::config::{CompactionConfig, HookConfig, HttpHookConfig, SearchConfig};
use crate::mcp::McpRegistry;
use crate::runtime::ConfiguredSandbox;
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::session_task::now_millis;
use crate::runtime::task_document::{PulseOutcome, TaskDocument, TaskDocumentCondenser, TaskInfo};
use crate::runtime::task_state::WorkingSetRecord;
use crate::runtime::timestamp::UtcTimestamp;
use crate::runtime::{ModelBackendKind, TaskMutationSummary};
use crate::tools::ToolOperator;
use crate::types::{ApiMessage, Content, StreamChunkMetadata};
use crate::usage::PulseTokens;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use tokio::sync::oneshot;

#[derive(Debug, Clone)]
pub struct UndoCheckpoint {
    pub tool_name: String,
    pub path: PathBuf,
    pub cleanup_path: Option<PathBuf>,
    pub previous_content: Option<Vec<u8>>,
}

use super::super::stream_block::StreamBlock;

#[derive(Debug, thiserror::Error)]
#[error("stream error ({code}): {message}")]
pub(crate) struct StreamFailure {
    pub(crate) code: String,
    pub(crate) message: String,
}

pub enum ConversationStreamUpdate {
    Delta(String),
    BlockStart {
        index: usize,
        block: StreamBlock,
    },
    BlockDelta {
        index: usize,
        delta: String,
    },
    BlockComplete {
        index: usize,
    },
    ToolApprovalRequest(ToolApprovalRequest),
    TranscriptLine(String),
    ServerMetadata(Box<StreamChunkMetadata>),
    CommandSessionStarted {
        session_id: u64,
        command: String,
    },
    CommandSessionAttached {
        session_id: u64,
        pid: Option<u32>,
    },
    CommandSessionFinished {
        session_id: u64,
    },
    ContextCompacted {
        messages_before: usize,
        messages_after: usize,
        summary: String,
    },
    StreamError(String),
}

impl ToolApprovalRequest {
    pub(crate) const REPOSITORY: &'static str = "repository_preflight";

    /// These need a decision for each call. No earlier or wider approval stands in for it.
    pub(crate) fn one_use(tool_name: &str) -> bool {
        matches!(tool_name, Self::REPOSITORY | "git_add" | "git_commit")
    }
}

#[derive(serde::Serialize)]
pub struct ToolApprovalRequest {
    pub(crate) request_id: String,
    /// Private runtime call binding. Hook confirmations have no model call.
    pub(crate) call_id: Option<String>,
    pub tool_name: String,
    pub input_preview: String,
    pub(crate) review: Option<Box<crate::runtime::GitReviewEnvelope>>,
    #[serde(skip)]
    pub response_tx: oneshot::Sender<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PulseToolPolicy {
    #[default]
    Default,
    LocalApi,
    TestsOnlyMutations,
    EditLoop {
        read_only: bool,
    },
}

pub struct ConversationManager {
    /// Position of the instruction shared by the attempts of this edit task.
    pub(super) edit_instruction: Option<usize>,
    pub(super) current_round_entry_start: usize,
    pub(super) progress_start: usize,
    pub(super) cancel: tokio_util::sync::CancellationToken,
    /// A worker keeps file_tools until the device returns. Only the caller
    /// holds file_results while waiting for this turn's bounded result.
    pub(super) file_tools: Arc<tokio::sync::RwLock<()>>,
    pub(super) file_results: Arc<tokio::sync::RwLock<()>>,
    pub(super) results: crate::runtime::task_state::evidence::ResultStore,
    pub(super) read_pages: super::results::HeldPages,
    pub(super) comparisons: super::comparisons::Comparisons,
    pub(super) round: super::results::RoundResults,
    pub(super) kept: crate::tools::memory::Room,
    pub(super) token_ratio: crate::runtime::token_budget::TokenRatio,
    pub(super) refused_prompt: Option<usize>,
    pub(super) prompt_log: super::prompt_log::PromptLog,
    pub(super) provider_ids: HashMap<String, String>,
    pub(super) client: Arc<ApiClient>,
    pub(crate) ledger: crate::tools::pulse_ledger::PulseLedger,
    pub(super) dispatch_counter: std::sync::atomic::AtomicU32,
    pub(super) tool_operator: ToolOperator,
    pub(super) mcp_registry: Option<Arc<McpRegistry>>,
    pub(super) sandbox: ConfiguredSandbox,
    pub(super) hooks: Vec<HookConfig>,
    pub(super) http_hooks: Vec<HttpHookConfig>,
    pub(super) search_config: SearchConfig,
    pub(super) api_messages: Vec<ApiMessage>,
    pub(super) effects: super::tools::effects::Journal,
    pub(super) task_doc: Option<TaskDocument>,
    pub(super) condenser: TaskDocumentCondenser,
    pub(super) tool_call_started_at: HashMap<String, UtcTimestamp>,
    pub(super) last_turn_tokens: PulseTokens,
    pub(super) undo_stack: Vec<UndoCheckpoint>,
    pub(super) max_undo_checkpoints: usize,
    pub(super) undo_enabled: bool,
    pub(super) compaction_config: CompactionConfig,
    pub(super) working_set: Option<WorkingSetRecord>,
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
        // A read is a page in every session. Only a session with targeted reads lets the page
        // choose between equal places of an edit; the others ask for more of the surroundings.
        let mut operator = operator;
        operator.edits_follow_reads = client.targeted_reads();
        Self {
            client: Arc::new(client),
            ledger: Default::default(),
            dispatch_counter: Default::default(),
            edit_instruction: None,
            current_round_entry_start: 0,
            progress_start: 0,
            cancel: Default::default(),
            file_tools: Default::default(),
            file_results: Default::default(),
            results: Default::default(),
            read_pages: Default::default(),
            comparisons: Default::default(),
            round: Default::default(),
            kept: operator.memory().none(),
            token_ratio: Default::default(),
            refused_prompt: None,
            prompt_log: Default::default(),
            provider_ids: Default::default(),
            tool_operator: operator,
            mcp_registry: None,
            sandbox: ConfiguredSandbox::default(),
            hooks,
            http_hooks,
            search_config: SearchConfig::default(),
            api_messages: Vec::new(),
            effects: Default::default(),
            task_doc: None,
            condenser: TaskDocumentCondenser::new(),
            tool_call_started_at: HashMap::new(),
            last_turn_tokens: PulseTokens::default(),
            undo_stack: Vec::new(),
            max_undo_checkpoints: 20,
            undo_enabled: true,
            compaction_config: CompactionConfig::default(),
            working_set: None,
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
            mock_tool_operator_responses: Some(Arc::new(Mutex::new(tool_operator_responses))),
            ..Self::new(client, ToolOperator::new(std::env::temp_dir()))
        }
    }

    // Keep client feedback distinct during compaction. Only the copy for
    // the provider uses the user role required by the wire protocols.
    pub(super) const FEEDBACK_ROLE: &'static str = "client_feedback";

    pub(super) fn push_feedback(&mut self, text: String) {
        self.api_messages.push(ApiMessage {
            role: Self::FEEDBACK_ROLE.into(),
            content: Content::Text(text),
            cache_hint: None,
        });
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
        self.request_messages()
    }

    pub fn clear_messages(&mut self) {
        self.api_messages.clear();
        self.edit_instruction = None;
        self.provider_ids.clear();
        self.refused_prompt = None;
        self.token_ratio = Default::default();
        self.prompt_log = Default::default();
        self.forget_pages();
        self.effects = Default::default();
        self.results = Default::default();
        self.task_doc = None;
        self.tool_call_started_at.clear();
        self.last_turn_tokens = PulseTokens::default();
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

    pub fn set_model_name(&self, name: impl Into<String>) {
        self.client.set_model_name(name);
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

    pub(crate) fn bind_task(&mut self, id: &str, record: Option<TaskDocument>) {
        if self.task_doc().is_some_and(|d| d.info.id != id) {
            self.results = Default::default();
        }
        if let Some(mut doc) = record {
            doc.info.active_grants.clear();
            self.task_doc = Some(doc);
        }
        self.ensure_task_doc();
        if let Some(doc) = self.task_doc.as_mut() {
            doc.info.id = id.to_owned();
        }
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
        let info = TaskInfo::initial(
            uuid::Uuid::new_v4().to_string(),
            self.client.model_name(),
            model_backend,
            now,
        );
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
        self.effects = Default::default();
        self.progress_start = 0;
        self.current_round_entry_start = 0;
        self.tool_call_started_at.clear();
    }

    pub(super) fn finish_turn_doc(&mut self, outcome: PulseOutcome, tokens: PulseTokens) {
        if let Some(doc) = self.task_doc.as_mut() {
            let now = now_millis();
            self.condenser.finish_turn(doc, outcome, tokens, now);
        }
        self.effects = Default::default();
        self.tool_operator.reads().drop_offered();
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

    pub(super) fn apply_doc_delta(&mut self, signal: RuntimeSignal) -> TaskMutationSummary {
        if let Some(doc) = self.task_doc.as_mut() {
            self.condenser.apply_runtime_signal(doc, signal)
        } else {
            TaskMutationSummary::default()
        }
    }

    pub fn push_undo_checkpoint(&mut self, checkpoint: UndoCheckpoint) {
        if self.max_undo_checkpoints == 0 {
            return;
        }
        if self.undo_stack.len() >= self.max_undo_checkpoints {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(checkpoint);
    }

    pub fn pop_undo_checkpoint(&mut self) -> Option<UndoCheckpoint> {
        self.undo_stack.pop()
    }

    pub fn undo_stack_len(&self) -> usize {
        self.undo_stack.len()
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
        let previous = std::fs::read(&abs).ok();
        Some(UndoCheckpoint {
            tool_name: tool_name.to_string(),
            path: abs,
            cleanup_path,
            previous_content: previous,
        })
    }
}

fn is_turn_mutation_tool(name: &str) -> bool {
    matches!(
        name,
        "write_file" | "apply_patch" | "edit_file" | "rename_file"
    )
}
