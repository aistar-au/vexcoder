use crate::runtime::tokio::sync::mpsc;
use anyhow::Result;
use std::collections::VecDeque;
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::mcp::McpRegistry;
use crate::runtime::json_handoff::{
    BatchProjection, PulseEndContext, RuntimeEnvelopeNormalizer, token_usage_from_turn_tokens,
};
use crate::runtime::{
    TaskState, UiUpdate,
    context::RuntimeContext,
    frontend::{FrontendAdapter, InputOccurrence},
    r#loop::Runtime,
    mode::RuntimeMode,
    project_instructions::load_instructions_for_workspace,
    resolve_configured_sandbox,
    task_state::{TaskId, TaskStatus},
};
use crate::session_notes::{build_api_client_with_notes, clear_notes_file};
use crate::state::{ConversationManager, ToolApprovalRequest};
use crate::tools::ToolOperator;
use crate::usage::PulseTokens;
use opentelemetry::KeyValue;
use std::path::PathBuf;
use tracing::Instrument;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Jsonl,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoApproveScope {
    Once,

    Task,
}

pub struct BatchRunOpts {
    pub max_turns: Option<usize>,
    pub auto_approve: Option<AutoApproveScope>,
    pub format: OutputFormat,
    pub resume_state: Option<TaskState>,
}

impl Default for BatchRunOpts {
    fn default() -> Self {
        Self {
            max_turns: None,
            auto_approve: None,
            format: OutputFormat::Jsonl,
            resume_state: None,
        }
    }
}

pub struct BatchResult {
    pub status: TaskStatus,
    pub output_lines: Vec<String>,
    pub turn_count: usize,
    pub task_id: TaskId,
}

pub struct BatchMode {
    task_id: TaskId,
    status: TaskStatus,
    turn_in_progress: bool,
    done: bool,
    max_turns: Option<usize>,
    auto_approve: Option<AutoApproveScope>,
    format: OutputFormat,
    notes_path: Option<PathBuf>,
    instructions_path: Option<String>,
    normalizer: RuntimeEnvelopeNormalizer,
    projection: BatchProjection,
    current_turn: usize,
    output_lines: Vec<String>,
}

impl BatchMode {
    pub fn new(
        task_id: TaskId,
        opts: BatchRunOpts,
        notes_path: Option<PathBuf>,
        instructions_path: Option<String>,
    ) -> Self {
        Self {
            normalizer: RuntimeEnvelopeNormalizer::new(task_id.clone()),
            task_id,
            status: TaskStatus::Ready,
            turn_in_progress: false,
            done: false,
            max_turns: opts.max_turns,
            auto_approve: opts.auto_approve,
            format: opts.format,
            notes_path,
            projection: BatchProjection::new(instructions_path.clone()),
            instructions_path,
            current_turn: 0,
            output_lines: Vec::new(),
        }
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn status(&self) -> &TaskStatus {
        &self.status
    }

    pub fn output_lines(&self) -> &[String] {
        &self.output_lines
    }

    fn approval_decision(&self, tool_name: &str) -> bool {
        tool_name != ToolApprovalRequest::REPOSITORY && self.auto_approve.is_some()
    }

    fn begin(&mut self, input: &str) {
        self.status = TaskStatus::Running;
        self.turn_in_progress = true;
        self.projection
            .apply(&self.normalizer.start_pulse(1, Some(input.to_owned())));
    }

    fn mark_max_turns_reached(&mut self) {
        // A zero budget rejects the task before any pulse or SSE event exists.
        self.status = TaskStatus::MaxTurnsReached;
        if self.format == OutputFormat::Jsonl {
            let summary = crate::pulse_evidence::SummaryRecord {
                summary: true,
                status: format!("{:?}", self.status),
                task_id: self.task_id.clone(),
                total_turns: 0,
                instructions_path: self.instructions_path.clone(),
                changed_files: vec![],
                session_tasks: vec![],
            };
            self.output_lines
                .push(serde_json::to_string(&summary).expect("batch summary"));
        }
        self.done = true;
    }

    fn consume(&mut self, update: &UiUpdate, tokens: PulseTokens) {
        if self.done || !self.turn_in_progress {
            return;
        }
        let end = matches!(update, UiUpdate::PulseComplete | UiUpdate::Error(_)).then(|| {
            PulseEndContext {
                usage: token_usage_from_turn_tokens(tokens),
                ..Default::default()
            }
        });
        for frame in self.normalizer.normalize_ui_update(update, end) {
            self.projection.apply(&frame);
        }
        let Some(status) = self.projection.status() else {
            return;
        };
        let records = std::mem::take(&mut self.projection).finish();
        self.status = status;
        self.current_turn = records.pulses.len();
        self.turn_in_progress = false;
        self.done = true;
        for record in records.pulses {
            self.output_lines.push(match self.format {
                OutputFormat::Jsonl => serde_json::to_string(&record).expect("batch pulse"),
                OutputFormat::Text => record.response,
            });
        }
        if self.format == OutputFormat::Jsonl
            && let Some(summary) = records.summary
        {
            self.output_lines
                .push(serde_json::to_string(&summary).expect("batch summary"));
        }
    }

    fn complete_without_model(&mut self, input: &str, message: String) {
        self.begin(input);
        self.consume(&UiUpdate::StreamDelta(message), PulseTokens::default());
        self.consume(&UiUpdate::PulseComplete, PulseTokens::default());
    }

    fn fail_without_model(&mut self, input: &str, message: String) {
        self.begin(input);
        self.consume(&UiUpdate::Error(message), PulseTokens::default());
    }

    fn try_handle_batch_memory_clear(&mut self, input: &str) -> bool {
        if input.trim() != "/memory clear" {
            return false;
        }

        if self.auto_approve.is_none() {
            self.fail_without_model(
                input,
                "[memory] /memory clear requires --auto-approve in batch mode".to_string(),
            );
            return true;
        }

        match clear_notes_file(self.notes_path.as_deref()) {
            Ok(()) => self.complete_without_model(input, "[memory: cleared]".to_string()),
            Err(e) => self.fail_without_model(input, format!("[memory] error clearing: {e}")),
        }
        true
    }
}

fn resolve_batch_project_instructions(config: &Config) -> (Option<String>, Option<String>) {
    let set = load_instructions_for_workspace(
        &config.working_dir,
        config.max_project_instructions_tokens,
    );
    set.emit_skip_warnings(config.max_project_instructions_tokens);
    (set.included_content(), set.display_path())
}

impl RuntimeMode for BatchMode {
    fn on_user_input(&mut self, input: String, ctx: &mut RuntimeContext) {
        if self.done {
            return;
        }
        let max_reached = self
            .max_turns
            .map(|max| self.current_turn >= max)
            .unwrap_or(false);
        if max_reached {
            self.mark_max_turns_reached();
            return;
        }
        if self.try_handle_batch_memory_clear(&input) {
            return;
        }
        self.begin(&input);
        ctx.start_pulse(input);
    }

    fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        match update {
            UiUpdate::ToolApprovalRequest(ToolApprovalRequest {
                tool_name,
                response_tx,
                ..
            }) => {
                let _ = response_tx.send(self.approval_decision(&tool_name));
            }
            update => {
                let tokens = if matches!(update, UiUpdate::PulseComplete) {
                    ctx.session_tokens_rollup().last_pulse()
                } else {
                    PulseTokens::default()
                };
                self.consume(&update, tokens);
            }
        }
    }

    fn is_pulse_in_progress(&self) -> bool {
        self.turn_in_progress
    }
}

pub struct BatchFrontend {
    pending: VecDeque<InputOccurrence>,
}

impl BatchFrontend {
    pub fn new(task: String) -> Self {
        let mut pending = VecDeque::new();
        pending.push_back(InputOccurrence::Text(task));
        Self { pending }
    }
}

impl FrontendAdapter<BatchMode> for BatchFrontend {
    fn poll_user_input(&mut self, mode: &BatchMode) -> Option<InputOccurrence> {
        if mode.is_done() {
            return None;
        }
        if mode.is_pulse_in_progress() {
            return None;
        }
        self.pending.pop_front()
    }

    fn render(&mut self, _mode: &BatchMode) {}

    fn should_quit(&self) -> bool {
        false
    }
}

pub struct BatchFrontendQuit {
    inner: BatchFrontend,
    done: bool,
}

impl BatchFrontendQuit {
    pub fn new(task: String) -> Self {
        Self {
            inner: BatchFrontend::new(task),
            done: false,
        }
    }

    pub fn set_done(&mut self) {
        self.done = true;
    }
}

impl FrontendAdapter<BatchMode> for BatchFrontendQuit {
    fn poll_user_input(&mut self, mode: &BatchMode) -> Option<InputOccurrence> {
        if mode.is_done() {
            self.done = true;
        }
        self.inner.poll_user_input(mode)
    }

    fn render(&mut self, mode: &BatchMode) {
        if mode.is_done() {
            self.done = true;
        }
    }

    fn should_quit(&self) -> bool {
        self.done
    }
}

pub fn build_batch_runtime(
    config: &Config,
    _task: String,
    opts: BatchRunOpts,
) -> Result<(Runtime<BatchMode>, RuntimeContext, TaskId)> {
    let task_id = opts
        .resume_state
        .as_ref()
        .map(|state| state.id.clone())
        .unwrap_or_else(uuid_task_id);
    let (sandbox, sandbox_warning) = resolve_configured_sandbox(&config.sandbox)?;
    let (instructions_text, instructions_path) = resolve_batch_project_instructions(config);
    let (client, notes_warning) = build_api_client_with_notes(config)?;
    let mcp_registry = McpRegistry::connect_all_blocking(&config.mcp_servers)?;
    crate::state::warm_codebase_index_with_config(&config.working_dir, &config.search);
    let client = client
        .with_project_instructions(instructions_text)
        .with_extra_tool_definitions(
            mcp_registry
                .as_ref()
                .map(|registry| registry.tool_definitions())
                .unwrap_or_default(),
        );
    if let Some(warning) = notes_warning {
        eprintln!("{warning}");
    }
    if let Some(warning) = sandbox_warning {
        eprintln!("{warning}");
    }
    let operator = ToolOperator::new(config.working_dir.clone());
    let conversation = ConversationManager::new_with_hooks(client, operator, config.hooks.clone())
        .with_search_config(config.search.clone())
        .with_sandbox(sandbox)
        .with_mcp_registry(mcp_registry)
        .with_compaction_config(config.compaction.clone());

    let (update_tx, update_rx) = mpsc::unbounded_channel::<UiUpdate>();
    let ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
    let mode = BatchMode::new(
        task_id.clone(),
        opts,
        config.notes_path.clone(),
        instructions_path,
    );
    let runtime = Runtime::new(mode, update_rx);

    Ok((runtime, ctx, task_id))
}

fn uuid_task_id() -> TaskId {
    let ts = crate::runtime::timestamp::unix_millis(std::time::SystemTime::now());
    format!("batch-{}", ts)
}

pub async fn run_batch(task: String, opts: BatchRunOpts, config: &Config) -> Result<BatchResult> {
    let task_id = opts
        .resume_state
        .as_ref()
        .map(|state| state.id.clone())
        .unwrap_or_else(uuid_task_id);
    let batch_span = tracing::info_span!(
        "batch_run",
        task_id = %task_id,
        trace_id = tracing::field::Empty,
        otel_span_id = tracing::field::Empty,
        max_turns = opts.max_turns.unwrap_or_default(),
        output_format = ?opts.format,
    );
    crate::observability::attach_standard_baggage(
        &batch_span,
        "cli",
        "batch",
        None,
        Some(&task_id),
    );
    crate::observability::set_span_attributes(
        &batch_span,
        [
            KeyValue::new("task.id", task_id.clone()),
            KeyValue::new("vex.batch.output_format", format!("{:?}", opts.format)),
        ],
    );

    async move {
        let (sandbox, sandbox_warning) = resolve_configured_sandbox(&config.sandbox)?;
        let (instructions_text, instructions_path) = resolve_batch_project_instructions(config);
        let (client, notes_warning) = build_api_client_with_notes(config)?;
        let mcp_registry = McpRegistry::connect_all_blocking(&config.mcp_servers)?;
        crate::state::warm_codebase_index_with_config(&config.working_dir, &config.search);
        let client = client
            .with_project_instructions(instructions_text)
            .with_extra_tool_definitions(
                mcp_registry
                    .as_ref()
                    .map(|registry| registry.tool_definitions())
                    .unwrap_or_default(),
            );
        if let Some(warning) = notes_warning {
            eprintln!("{warning}");
        }
        if let Some(warning) = sandbox_warning {
            eprintln!("{warning}");
        }
        let operator = ToolOperator::new(config.working_dir.clone());
        let conversation =
            ConversationManager::new_with_hooks(client, operator, config.hooks.clone())
                .with_search_config(config.search.clone())
                .with_sandbox(sandbox)
                .with_mcp_registry(mcp_registry)
                .with_compaction_config(config.compaction.clone());

        let (update_tx, mut update_rx) = mpsc::unbounded_channel::<UiUpdate>();
        let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
        let mut mode = BatchMode::new(
            task_id.clone(),
            opts,
            config.notes_path.clone(),
            instructions_path,
        );

        ctx.populate_local_server_info().await;

        mode.on_user_input(task, &mut ctx);

        if mode.is_done() {
            ctx.shutdown_resources().await;
            return Ok(BatchResult {
                status: mode.status,
                output_lines: mode.output_lines,
                turn_count: mode.current_turn,
                task_id,
            });
        }

        let spinner = if console::Term::stderr().is_term() {
            let pb = indicatif::ProgressBar::new_spinner();
            pb.set_style(
                indicatif::ProgressStyle::default_spinner()
                    .template("{spinner:.magenta} {msg}")
                    .expect("valid template"),
            );
            pb.set_message("working…");
            pb.enable_steady_tick(std::time::Duration::from_millis(100));
            Some(pb)
        } else {
            None
        };

        while let Some(update) = update_rx.recv().await {
            mode.on_model_update(update, &mut ctx);
            if let Some(ref pb) = spinner {
                pb.set_message(format!("pulse {} · working…", mode.current_turn));
            }
            if mode.is_done() {
                break;
            }
        }

        if let Some(pb) = spinner {
            pb.finish_and_clear();
        }

        ctx.shutdown_resources().await;

        Ok(BatchResult {
            status: mode.status,
            output_lines: mode.output_lines,
            turn_count: mode.current_turn,
            task_id,
        })
    }
    .instrument(batch_span)
    .await
}

#[cfg(test)]
pub async fn run_batch_mode(task: &str, _max_turns: usize) -> Result<BatchResult> {
    use crate::api::{ApiClient, mock_client::MockApiClient};
    use crate::state::ConversationManager;
    use std::collections::HashMap;
    use std::sync::Arc;

    let mock = Arc::new(MockApiClient::new(vec![vec![]]));
    let client = ApiClient::new_mock(mock);
    let conversation = ConversationManager::new_mock(client, HashMap::new());

    let (update_tx, mut update_rx) = mpsc::unbounded_channel::<UiUpdate>();
    let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
    let opts = BatchRunOpts {
        max_turns: Some(_max_turns),
        ..Default::default()
    };
    let task_id = "test-task".to_string();
    let mut mode = BatchMode::new(task_id.clone(), opts, None, None);

    mode.on_user_input(task.to_string(), &mut ctx);

    if mode.is_done() {
        return Ok(BatchResult {
            status: mode.status,
            output_lines: mode.output_lines,
            turn_count: mode.current_turn,
            task_id,
        });
    }

    while let Some(update) = update_rx.recv().await {
        mode.on_model_update(update, &mut ctx);
        if mode.is_done() {
            break;
        }
    }

    Ok(BatchResult {
        status: mode.status,
        output_lines: mode.output_lines,
        turn_count: mode.current_turn,
        task_id,
    })
}

#[cfg(test)]
pub async fn run_batch_mode_with_opts(task: &str, opts: BatchRunOpts) -> Result<BatchResult> {
    use crate::api::{ApiClient, mock_client::MockApiClient};
    use crate::state::ConversationManager;
    use std::collections::HashMap;
    use std::sync::Arc;

    let mock = Arc::new(MockApiClient::new(vec![vec![]]));
    let client = ApiClient::new_mock(mock);
    let conversation = ConversationManager::new_mock(client, HashMap::new());

    let (update_tx, mut update_rx) = mpsc::unbounded_channel::<UiUpdate>();
    let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
    let task_id = "test-task".to_string();
    let mut mode = BatchMode::new(task_id.clone(), opts, None, None);

    mode.on_user_input(task.to_string(), &mut ctx);

    if mode.is_done() {
        return Ok(BatchResult {
            status: mode.status,
            output_lines: mode.output_lines,
            turn_count: mode.current_turn,
            task_id,
        });
    }

    while let Some(update) = update_rx.recv().await {
        mode.on_model_update(update, &mut ctx);
        if mode.is_done() {
            break;
        }
    }

    Ok(BatchResult {
        status: mode.status,
        output_lines: mode.output_lines,
        turn_count: mode.current_turn,
        task_id,
    })
}

#[cfg(test)]
pub async fn capture_batch_jsonl(task: &str, max_turns: usize) -> Result<String> {
    let result = run_batch_mode(task, max_turns).await?;
    Ok(result.output_lines.join("\n"))
}

#[cfg(test)]
pub async fn capture_batch_text(task: &str, max_turns: usize) -> Result<String> {
    use crate::api::{ApiClient, mock_client::MockApiClient};
    use crate::state::ConversationManager;
    use std::collections::HashMap;
    use std::sync::Arc;

    let mock = Arc::new(MockApiClient::new(vec![vec![]]));
    let client = ApiClient::new_mock(mock);
    let conversation = ConversationManager::new_mock(client, HashMap::new());

    let (update_tx, mut update_rx) = mpsc::unbounded_channel::<UiUpdate>();
    let mut ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
    let opts = BatchRunOpts {
        max_turns: Some(max_turns),
        format: OutputFormat::Text,
        ..Default::default()
    };
    let task_id = "test-task".to_string();
    let mut mode = BatchMode::new(task_id.clone(), opts, None, None);

    mode.on_user_input(task.to_string(), &mut ctx);

    if mode.is_done() {
        return Ok(mode.output_lines.join("\n"));
    }

    while let Some(update) = update_rx.recv().await {
        mode.on_model_update(update, &mut ctx);
        if mode.is_done() {
            break;
        }
    }

    Ok(mode.output_lines.join("\n"))
}

#[cfg(test)]
mod tests;
