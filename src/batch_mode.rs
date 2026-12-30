use anyhow::Result;
#[cfg(test)]
use std::collections::HashMap;
use std::collections::VecDeque;
#[cfg(test)]
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::pulse_evidence::{SummaryRecord, TurnEvidenceRecord};
#[cfg(test)]
use crate::runtime::EditLoopOutcome;
use crate::runtime::{
    AcceptedFrame, EditLoop, TaskState, UiUpdate,
    context::RuntimeContext,
    frontend::{FrontendAdapter, InputOccurrence},
    json_handoff::BatchProjection,
    r#loop::Runtime,
    mode::RuntimeMode,
    task_run::TaskRun,
    task_state::{TaskId, TaskStatus},
};
use crate::session_notes::clear_notes_file;
#[cfg(test)]
use crate::state::ConversationManager;
#[cfg(test)]
use crate::tools::ToolOperator;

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
    edit_loop: EditLoop,
    turn_in_progress: bool,
    done: bool,
    max_turns: Option<usize>,
    auto_approve: Option<AutoApproveScope>,
    format: OutputFormat,
    notes_path: Option<PathBuf>,
    instructions_path: Option<String>,
    current_turn: usize,
    writer: Option<TaskRun>,
    current_response: BatchProjection,
    output_lines: Vec<String>,
}

impl BatchMode {
    pub fn new(
        task_id: TaskId,
        opts: BatchRunOpts,
        notes_path: Option<PathBuf>,
        instructions_path: Option<String>,
    ) -> Self {
        let mut edit_loop = EditLoop::new(task_id.clone());
        if let Some(limit) = opts.max_turns {
            edit_loop = edit_loop.with_max_turns(limit.try_into().unwrap_or(u8::MAX));
        }
        Self {
            edit_loop,
            task_id,
            status: TaskStatus::Ready,
            turn_in_progress: false,
            done: false,
            max_turns: opts.max_turns,
            auto_approve: opts.auto_approve,
            format: opts.format,
            notes_path,
            current_response: BatchProjection::new(instructions_path.clone()),
            instructions_path,
            current_turn: 0,
            writer: None,
            output_lines: Vec::new(),
        }
    }

    fn configured(mut self, config: &Config, sandbox: crate::runtime::ConfiguredSandbox) -> Self {
        self.edit_loop = self
            .edit_loop
            .with_working_dir(config.working_dir.clone())
            .with_profile(config.model_profile.clone())
            .with_sandbox(sandbox);
        self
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

    fn approval_decision(&mut self, request: &crate::state::ToolApprovalRequest) -> bool {
        use crate::runtime::approval::{Capability, capability_for_tool_name};
        // Match the registered local capabilities. External operations need a scoped grant.
        if !matches!(
            capability_for_tool_name(&request.tool_name),
            Some(
                Capability::ReadFile
                    | Capability::WriteFile
                    | Capability::ApplyPatch
                    | Capability::RunCommand
            )
        ) {
            return false;
        }
        self.consume_approval()
    }

    fn consume_approval(&mut self) -> bool {
        match self.auto_approve {
            Some(AutoApproveScope::Once) => {
                self.auto_approve.take();
                true
            }
            Some(AutoApproveScope::Task) => true,
            None => false,
        }
    }

    fn write_record(&mut self, record: TurnEvidenceRecord) {
        self.current_turn += 1;
        match self.format {
            OutputFormat::Jsonl => self
                .output_lines
                .push(serde_json::to_string(&record).expect("pulse record")),
            OutputFormat::Text => {
                if self.current_turn > 1 {
                    self.output_lines.push(String::new());
                }
                self.output_lines.push(record.response);
            }
        }
    }

    fn finish_summary(&mut self, status: TaskStatus) {
        self.done = true;
        self.turn_in_progress = false;
        self.status = status;
        let summary = std::mem::take(&mut self.current_response).finish().summary;
        if self.format == OutputFormat::Jsonl {
            let mut record = summary.unwrap_or_else(|| SummaryRecord {
                summary: true,
                status: String::new(),
                task_id: self.task_id.clone(),
                total_turns: self.current_turn,
                instructions_path: self.instructions_path.clone(),
                changed_files: vec![],
                session_tasks: vec![],
            });
            record.status = format!("{:?}", self.status);
            self.output_lines
                .push(serde_json::to_string(&record).expect("summary record"));
        }
    }

    fn local_result(&mut self, input: &str, message: String, status: TaskStatus) {
        self.write_record(TurnEvidenceRecord {
            pulse: self.current_turn + 1,
            input: input.into(),
            response: message,
            instructions_path: self.instructions_path.clone(),
            changed_files: vec![],
            command_history: vec![],
            tokens: Default::default(),
        });
        self.finish_summary(status);
    }

    fn publish(&mut self, input: Option<String>, update: Option<UiUpdate>, ctx: &RuntimeContext) {
        let init = self.writer.is_none();
        let writer = self
            .writer
            .get_or_insert_with(|| TaskRun::local(self.task_id.clone()));
        let publish = || -> Result<()> {
            if init {
                writer.begin(1, input.unwrap_or_default())?;
            }
            if let Some(update) = update {
                writer.ingest(update, ctx.session_tokens_rollup().last_pulse())?;
            }
            Ok(())
        };
        if let Err(e) = publish() {
            self.local_result("", e.to_string(), TaskStatus::Failed);
            return;
        }
        for frame in writer.drain() {
            self.on_accepted(&frame, ctx);
        }
    }

    fn try_handle_batch_memory_clear(&mut self, input: &str) -> bool {
        if input.trim() != "/memory clear" {
            return false;
        }

        if !self.consume_approval() {
            self.local_result(
                input,
                "[memory] /memory clear requires --auto-approve in batch mode".to_string(),
                TaskStatus::Failed,
            );
            return true;
        }

        match clear_notes_file(self.notes_path.as_deref()) {
            Ok(()) => self.local_result(
                input,
                "[memory: cleared]".to_string(),
                TaskStatus::Completed,
            ),
            Err(e) => self.local_result(
                input,
                format!("[memory] error clearing: {e}"),
                TaskStatus::Failed,
            ),
        }
        true
    }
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
            self.finish_summary(TaskStatus::MaxTurnsReached);
            return;
        }
        if self.try_handle_batch_memory_clear(&input) {
            return;
        }
        self.status = TaskStatus::Running;
        self.turn_in_progress = true;
        self.publish(Some(input.clone()), None, ctx);
        if ctx.project_results
            && let Some(writer) = self.writer.take()
        {
            ctx.project_local(writer);
        }
        if self.done {
            return;
        }
        ctx.start_edit_loop(self.edit_loop.clone(), input);
    }

    fn on_accepted(&mut self, frame: &std::sync::Arc<AcceptedFrame>, _: &RuntimeContext) {
        if self.done {
            return;
        }
        self.current_response.accepted(frame);
        for record in self.current_response.take_completed() {
            self.write_record(record);
        }
        if let Some(status) = self.current_response.status() {
            self.finish_summary(status);
        }
    }

    fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        if self.done {
            return;
        }
        match update {
            UiUpdate::Accepted(frame) => self.on_accepted(&frame, ctx),
            UiUpdate::ValidationReady(_) => {}
            UiUpdate::ToolApprovalRequest(req) => {
                let approved = self.approval_decision(&req);
                let _ = req.response_tx.send(approved);
            }
            _ if !self.turn_in_progress => {}
            UiUpdate::PulseComplete => self.publish(
                None,
                Some(UiUpdate::Error("Missing completion verdict".into())),
                ctx,
            ),
            other => self.publish(None, Some(other), ctx),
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
    let (ctx, update_rx, bootstrap) =
        crate::app::build_task_context(config, crate::app::ExecutionProfile::Batch)?;
    for warning in [bootstrap.notes_warning, bootstrap.sandbox_warning]
        .into_iter()
        .flatten()
    {
        eprintln!("{warning}");
    }
    let record = opts
        .resume_state
        .as_ref()
        .map(|saved| crate::runtime::TaskDocumentCondenser.restore_from_snapshot(saved.clone()));
    ctx.bind_task(&task_id, record);
    let instructions_path = bootstrap.instructions_path;
    let sandbox = bootstrap.sandbox;
    let mode = BatchMode::new(
        task_id.clone(),
        opts,
        config.notes_path.clone(),
        instructions_path,
    )
    .configured(config, sandbox);
    let runtime = Runtime::new(mode, update_rx);

    Ok((runtime, ctx, task_id))
}

fn uuid_task_id() -> TaskId {
    let ts = crate::runtime::timestamp::unix_millis(std::time::SystemTime::now());
    format!("batch-{}", ts)
}

pub async fn run_batch(task: String, opts: BatchRunOpts, config: &Config) -> Result<BatchResult> {
    let (mut runtime, mut ctx, task_id) = build_batch_runtime(config, String::new(), opts)?;
    let batch_span = tracing::info_span!(
        "batch_run",
        task_id = %task_id,
        trace_id = tracing::field::Empty,
        otel_span_id = tracing::field::Empty,
        max_turns = runtime.mode.max_turns.unwrap_or_default(),
        output_format = ?runtime.mode.format,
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
            KeyValue::new(
                "vex.batch.output_format",
                format!("{:?}", runtime.mode.format),
            ),
        ],
    );

    async move {
        ctx.populate_local_server_info().await;
        let mut frontend = BatchFrontendQuit::new(task);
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

        runtime.run(&mut frontend, &mut ctx).await;
        let mode = runtime.mode;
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

    let (update_tx, mut update_rx) = crate::runtime::inbox::channel();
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

    let (update_tx, mut update_rx) = crate::runtime::inbox::channel();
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

    let (update_tx, mut update_rx) = crate::runtime::inbox::channel();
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
