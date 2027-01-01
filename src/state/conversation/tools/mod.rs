use super::comparisons::{COMPARE, Compared, Input};
use super::core::Produced;
use super::history::resolve_history_limits;
use super::{ConversationManager, ConversationStreamUpdate, PulseToolPolicy, ToolApprovalRequest};
use crate::api::client::is_readonly_tool;
use crate::config::{HookOnFail, HookTrigger, SearchConfig};
use crate::mcp::McpRegistry;
use crate::runtime::command::CommandStop;
use crate::runtime::task_state::evidence;
use crate::runtime::{
    CommandRequest, CommandRunner, ConfiguredSandbox, DefaultCommandRunner, SandboxDriver,
    ToolPolicy, format_command_session_cancelled, format_command_session_exit,
    format_command_session_output, format_command_session_started,
};
use crate::tool_evidence::{Evidence, Outcome, Source};
use crate::tools::FilePage;
use crate::tools::ToolOperator;
use crate::tools::embed::EmbeddingConfig;
use crate::tools::memory::Room;
use crate::tools::records::{self, Comparison, Side};
use crate::tools::search;
use crate::tools::semantic;
use anyhow::{Context, Result, bail};
use reqwest;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(all(test, not(windows)))]
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

use self::index::{refresh_codebase_index, search_index};

#[cfg(all(test, not(windows)))]
static HOOK_WARNINGS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static RUN_COMMAND_SESSION_IDS: AtomicU64 = AtomicU64::new(1 << 63);

#[derive(Debug, thiserror::Error)]
#[error(
    "The write started, but its result is unknown. Read the file again with read_file before editing."
)]
pub(super) struct UnknownWrite;

fn emit_hook_warning(message: String) {
    eprintln!("{message}");
    #[cfg(all(test, not(windows)))]
    HOOK_WARNINGS.lock().unwrap().push(message);
}

#[cfg(all(test, not(windows)))]
pub(super) fn take_hook_warnings() -> Vec<String> {
    std::mem::take(&mut *HOOK_WARNINGS.lock().unwrap())
}

#[derive(Debug, thiserror::Error)]
#[error("Post-hook failed after dispatch")]
pub(super) struct PostHookFailure {
    output: String,
}

impl PostHookFailure {
    // The hook ran after the tool succeeded. Keep the tool output in its own result.
    pub(super) fn separate(result: &mut Result<String>, notices: &mut Vec<String>) {
        if let Err(error) = result
            && let Some(post) = error.downcast_ref::<Self>()
        {
            notices.push(format!("{error:#}"));
            *result = Ok(post.output.clone());
        }
    }
}

impl ConversationManager {
    pub(super) async fn request_tool_approval<'a>(
        &self,
        call: &'a CheckedCall,
        writes: &[crate::tools::operator::ApprovalFile],
        preview: Option<String>,
        review: Option<Arc<crate::tools::operator::git_review::GitReview>>,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Option<Grant<'a>> {
        let mut grant = Grant::new(self, call);
        let preview = preview.or_else(|| review.as_ref().map(|review| review.describe()));
        let envelope = review.as_ref().map(|review| Box::new(review.envelope()));
        grant.review = review;
        self.request_approval(
            Some(call.id()),
            call.name(),
            preview.unwrap_or_else(|| tool_input_preview(call.name(), call.input())),
            envelope,
            writes,
            stream_delta_tx,
        )
        .await
        .then_some(grant)
    }

    /// The sandbox of a leased worktree's Git calls, from the session's own setting.
    fn git_sandbox(&self) -> Arc<dyn crate::git::GitSandbox> {
        Arc::new(crate::git::OsSandbox(self.sandbox.kind()))
    }

    /// The Git state that the user is about to decide on.
    pub(super) async fn review_git(
        &self,
        call: &CheckedCall,
    ) -> Result<Option<Arc<crate::tools::operator::git_review::GitReview>>> {
        if !crate::git::GitTool::changes_repository(call.name()) {
            return Ok(None);
        }
        let mut operator = self.tool_operator.clone();
        operator.git_sandbox = self.git_sandbox();
        let (name, input) = (call.name().to_owned(), call.input().clone());
        let review = tokio::task::spawn_blocking(move || operator.review_git(&name, &input));
        Ok(review.await??.map(Arc::new))
    }

    async fn request_approval(
        &self,
        call_id: Option<&str>,
        name: &str,
        mut input_preview: String,
        review: Option<Box<crate::runtime::GitReviewEnvelope>>,
        writes: &[crate::tools::operator::ApprovalFile],
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> bool {
        let Some(tx) = stream_delta_tx else {
            return false;
        };

        let (response_tx, response_rx) = oneshot::channel();
        for file in writes {
            input_preview.push_str(&format!("\nReviewed file: {}", file.describe()));
        }
        let request = ToolApprovalRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            call_id: call_id.map(str::to_owned),
            tool_name: name.to_string(),
            input_preview,
            review,
            response_tx,
        };

        if tx
            .send(ConversationStreamUpdate::ToolApprovalRequest(request))
            .is_err()
        {
            return false;
        }

        let approved = response_rx.await.unwrap_or(false);
        self.unless_cancelled().await;
        approved
    }

    #[cfg(test)]
    pub(super) async fn execute_tool_with_timeout_with_updates(
        &self,
        name: &str,
        input: &serde_json::Value,
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Result<String> {
        let call = CheckedCall::new(
            "test",
            name,
            input.clone(),
            crate::api::stream::text_normaliser::ArgumentSource::Json,
            self.client.tool_policy(),
            self.client.extra_tool_definitions(),
        )
        .map_err(anyhow::Error::msg)?;
        self.execute_with_evidence(
            &mut Produced::default(),
            &call,
            tool_timeout,
            stream_delta_tx,
        )
        .await
    }

    pub(super) async fn execute_with_evidence(
        &self,
        produced: &mut Produced,
        call: &CheckedCall,
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Result<String> {
        self.execute_approved(
            produced,
            call,
            tool_timeout,
            stream_delta_tx,
            Default::default(),
        )
        .await
    }

    pub(super) async fn execute_approved(
        &self,
        produced: &mut Produced,
        call: &CheckedCall,
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
        writes: Arc<[crate::tools::operator::ApprovalFile]>,
    ) -> Result<String> {
        self.execute_proposal(
            produced,
            (call, None),
            tool_timeout,
            stream_delta_tx,
            None,
            writes,
        )
        .await
    }

    pub(super) async fn execute_proposal(
        &self,
        produced: &mut Produced,
        (call, grant): (&CheckedCall, Option<Grant<'_>>),
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
        proposal: Option<Arc<Vec<crate::tools::pulse_ledger::ApprovedWrite>>>,
        writes: Arc<[crate::tools::operator::ApprovalFile]>,
    ) -> Result<String> {
        let (name, input) = (call.name(), call.input());

        let policy = self.client.tool_policy();
        match policy {
            ToolPolicy::Chat => {
                bail!("tool use is disabled in chat mode");
            }
            ToolPolicy::Plan if !is_readonly_tool(name) => {
                bail!("tool '{}' is not available in plan (read-only) mode", name);
            }
            _ => {}
        }

        // A cursor stands for a file and a place. Hooks and rules get the file.
        let git_page = if name == "git_output" {
            Some(
                self.read_pages
                    .git
                    .lookup(input["cursor"].as_str().unwrap_or_default(), self.task_id())?,
            )
        } else {
            None
        };
        let mut place = None;
        let mut named = None;
        if name == "read_file"
            && (self.client.targeted_reads()
                || self.ledger.verification_reads
                || self.asks_for_stored(input))
        {
            let (path, start) = self.start_of_read(input, config::read_file_max_lines())?;
            if !input["cursor"].is_null() {
                let mut with_path = input.clone();
                with_path["path"] = path.as_str().into();
                named = Some(with_path);
            }
            place = Some((path, start));
        }
        let input = named.as_ref().unwrap_or(input);
        let mut inputs = None;
        if name == COMPARE {
            match input["cursor"].is_null() {
                true => inputs = Some(self.inputs_of_comparison(input)?),
                false => produced.compared = Some(self.next_of_comparison(input)?),
            }
        }

        // Wait for an earlier writer before starting hooks or non-file tools.
        if self.file_tools.try_read().is_err() {
            drop(self.alone_or_with_readers(name, tool_timeout).await?);
        }
        let mut review = None;
        if grant.is_some_and(|mut grant| {
            review = grant.review.take();
            !grant.redeem(self, call)
        }) {
            bail!("The call or its policy changed after approval. Request a new decision.");
        }
        let tool_name = name.to_string();
        self.run_hooks(
            HookTrigger::PreTool,
            &tool_name,
            input,
            tool_timeout,
            stream_delta_tx,
        )
        .await?;
        self.run_http_hooks(HookTrigger::PreTool, &tool_name, input, tool_timeout)
            .await?;

        let mut confirmed_read = false;
        let mut delivery = None;
        let request = async {
            if produced.compared.is_some() {
                Ok(String::new())
            } else if name == "run_command" {
                execute_run_command_tool(
                    &self.tool_operator,
                    &self.sandbox,
                    input,
                    tool_timeout,
                    &self.cancel,
                    stream_delta_tx,
                )
                .await
            } else if name == "codebase_search" {
                execute_codebase_search_tool(&self.tool_operator, &self.search_config, input).await
            } else if name.starts_with("mcp.") {
                let mut record =
                    execute_mcp_tool(self.mcp_registry.as_ref(), name, input, tool_timeout).await;
                let result = record.as_result();
                record.full_text = None;
                produced.evidence = Some(Box::new(record));
                result
            } else {
                let task_name = tool_name.clone();
                let task_input = input.clone();
                let task_search_config = self.search_config.clone();
                let limits = resolve_history_limits(self.client.is_local_endpoint());
                let most = limits.max_tool_result_history_chars;
                // A read that nobody waits for any more stops at its next piece.
                let stop = self.cancel.child_token();
                let _stop_with_the_call = stop.clone().drop_guard();
                let admitted = self.admit(name, tool_timeout).await?;
                let mut task_executor = self.tool_operator.until(move || stop.is_cancelled());
                let write_claim = matches!(
                    name,
                    "edit_file" | "write_file" | "apply_patch" | "rename_file"
                )
                .then(|| Arc::new(std::sync::atomic::AtomicBool::new(false)));
                let keys = write_claim
                    .as_ref()
                    .map(|_| Arc::new(std::sync::OnceLock::new()));
                let worker_keys = keys.clone();
                task_executor.write_claim = write_claim.clone();
                task_executor.approved = writes;
                task_executor.approved_writes = proposal;
                task_executor.git_review = review;
                task_executor.git_sandbox = self.git_sandbox();
                #[cfg(test)]
                let task_mock_responses = self.mock_tool_operator_responses.clone();

                // The caller holds the turn through delivery. On timeout the worker still holds
                // it until its buffers and permit are released, including on early return.
                let turn = self.alone_or_with_readers(name, tool_timeout).await?;
                // Register only after acquiring the workspace. A queued call can
                // stop immediately even when an earlier write still holds it.
                delivery = Some(self.file_results.read().await);
                let running = Arc::clone(&turn);
                let task_id = self.task_id().cloned();
                let mut task = tokio::task::spawn_blocking(move || {
                    // Locals drop in reverse order. Release admission before waking a writer.
                    let (_running, admitted) = (running, admitted);
                    task_executor.go_on()?;
                    task_executor.recheck_approval()?;
                    if let Some(keys) = worker_keys {
                        let files = task_executor.write_keys(&task_input)?;
                        keys.get_or_init(|| files);
                    }
                    #[cfg(test)]
                    if task_mock_responses.is_some() && task_name == "read_file" {
                        let text = call_tool_blocking_with_operator(
                            &task_executor,
                            &task_name,
                            &task_input,
                            &task_search_config,
                            task_mock_responses,
                        )?;
                        return Ok(Done {
                            text,
                            ..Done::default()
                        });
                    }

                    if let Some(position) = git_page {
                        let state =
                            crate::runtime::TaskState::state_dir_from(task_executor.working_dir());
                        return Ok(Done {
                            text: position.read(&state, most)?,
                            ..Done::default()
                        });
                    }
                    if let Some((path, start)) = place {
                        let page = match evidence::stored_number(&path) {
                            Some(number) => {
                                let folder = task_executor.working_dir();
                                let state = crate::runtime::TaskState::state_dir_from(folder);
                                let task = task_id.as_deref().ok_or_else(|| {
                                    anyhow::anyhow!("result_unknown: there is no task.")
                                })?;
                                let file = evidence::stored_file(&state, task, number)?;
                                task_executor.read_stored_page(&path, &file, &start, most)?
                            }
                            None => task_executor.read_page(&path, &start, most)?,
                        };
                        return Ok(Done {
                            confirmed_read: page.empty_file(),
                            page: Some(Box::new(page)),
                            ..Done::default()
                        });
                    }
                    if task_name == "read_file" {
                        let (text, confirmed_read) =
                            routing::read_range(&task_executor, &task_input)?;
                        return Ok(Done {
                            room: admitted.map(|reader| reader.keep(text.capacity())),
                            text,
                            confirmed_read,
                            ..Done::default()
                        });
                    }
                    if task_name == "list_files" {
                        let (text, confirmed_read) = task_executor.list_entries(
                            first_tool_string(&task_input, &["path", "dir", "directory", "root"]),
                            first_tool_usize(&task_input, &["max_entries", "max_results", "limit"])
                                .unwrap_or(100),
                        )?;
                        return Ok(Done {
                            room: admitted.map(|reader| reader.keep(text.capacity())),
                            text,
                            confirmed_read,
                            ..Done::default()
                        });
                    }
                    if let Some(inputs) = &inputs {
                        let key = task_input["key"].as_str().unwrap_or_default();
                        let found = compare(&task_executor, inputs, key)?;
                        return Ok(Done {
                            compared: Some(Compared::New(Box::new(found))),
                            ..Done::default()
                        });
                    }
                    let result = call_tool_routing_with_config(
                        &task_executor,
                        &task_name,
                        &task_input,
                        &task_search_config,
                    );
                    result.map(|text| {
                        let room = admitted.map(|reader| reader.keep(text.capacity()));
                        Done {
                            text,
                            room,
                            ..Done::default()
                        }
                    })
                });

                let waiting = task.abort_handle();
                let deadline = tokio::time::Instant::now() + tool_timeout;
                let first = tokio::select! {
                    biased;
                    result = tokio::time::timeout_at(deadline, &mut task) => Some(result),
                    _ = self.cancel.cancelled() => {
                        waiting.abort();
                        if write_claim.as_ref().is_some_and(|c| c.load(Ordering::Acquire)) {
                            None
                        } else {
                            Some(tokio::time::timeout_at(deadline, &mut task).await)
                        }
                    }
                };
                // A deadline before the claim prevents the write. After the claim
                // the worker keeps its turn even if this second wait ends first.
                let ended = match first {
                    Some(Ok(joined)) => Ok(joined),
                    Some(Err(limit))
                        if !write_claim.is_some_and(|c| c.swap(true, Ordering::AcqRel)) =>
                    {
                        Err(limit)
                    }
                    _ => match tokio::time::timeout(tool_timeout, task).await {
                        Ok(joined) => Ok(joined),
                        Err(_) => {
                            if let Some(files) = keys.as_ref().and_then(|keys| keys.get()) {
                                self.tool_operator.mark_uncertain(files);
                            }
                            return Err(UnknownWrite.into());
                        }
                    },
                };
                match ended {
                    Ok(join_result) => match join_result {
                        Ok(result) => result.map(|done| {
                            confirmed_read = done.confirmed_read;
                            produced.room = done.room;
                            produced.compared = done.compared;
                            produced.page = done.page;
                            done.text
                        }),
                        Err(join_error) if join_error.is_cancelled() => {
                            // It never ran, and the cancel waits for the turn.
                            drop(turn);
                            drop(delivery.take());
                            self.unless_cancelled().await;
                            bail!("Tool execution task failed for {tool_name}: {join_error}")
                        }
                        Err(join_error) => Err(anyhow::anyhow!(
                            "Tool execution task failed for {tool_name}: {join_error}"
                        )),
                    },
                    Err(_) => {
                        waiting.abort();
                        Err(anyhow::anyhow!(
                            "Tool execution timed out after {}s for {tool_name}",
                            tool_timeout.as_secs()
                        ))
                    }
                }
            }
        };
        let tool_result = self.with_receipt(call, request, tool_timeout).await;
        // Preserve the completed file result across journal publication on cancel.
        drop(delivery);

        if let Ok(output) = &tool_result
            && !self.cancel.is_cancelled()
        {
            let failure = || PostHookFailure {
                output: output.clone(),
            };
            self.run_hooks(
                HookTrigger::PostTool,
                &tool_name,
                input,
                tool_timeout,
                stream_delta_tx,
            )
            .await
            .with_context(failure)?;
            self.run_http_hooks(HookTrigger::PostTool, &tool_name, input, tool_timeout)
                .await
                .with_context(failure)?;
        }

        // A nonempty page counts only when accepted. A missing or empty
        // file has no lines to offer. A queued or failed read supplies neither.
        if !self.cancel.is_cancelled()
            && matches!(name, "read_file" | "list_files")
            && let Some(path) = input["path"].as_str()
            && (confirmed_read
                || tool_result
                    .as_ref()
                    .is_err_and(|e| e.is::<crate::tools::operator::MissingRead>()))
        {
            self.tool_operator.offer_confirmation(call.id(), path);
        }
        tool_result
    }

    /// Calls that read may run together. One that changes something runs alone.
    async fn alone_or_with_readers(&self, name: &str, most: Duration) -> Result<Turn> {
        let files = Arc::clone(&self.file_tools);
        let turn = async {
            let turn: Turn = match is_readonly_tool(name) {
                true => Arc::new(files.read_owned().await),
                false => Arc::new(files.write_owned().await),
            };
            turn
        };
        tokio::select! {
            biased;
            turn = tokio::time::timeout(most, turn) => turn.map_err(|_| anyhow::anyhow!(
                "{name} did not start: for {}s an earlier call had not ended",
                most.as_secs()
            )),
            _ = self.cancel.cancelled() => {
                self.unless_cancelled().await;
                bail!("{name} did not start: the pulse was cancelled")
            }
        }
    }

    async fn run_hooks(
        &self,
        trigger: HookTrigger,
        tool_name: &str,
        input: &serde_json::Value,
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Result<()> {
        if self.hooks.is_empty() {
            return Ok(());
        }

        let primary_path = input
            .get("path")
            .or_else(|| input.get("file_path"))
            .or_else(|| input.get("file"))
            .or_else(|| input.get("filename"))
            .or_else(|| input.get("old_path"))
            .or_else(|| input.get("from"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let runner = DefaultCommandRunner::new();
        let sandbox = self.sandbox.clone();

        for hook in &self.hooks {
            if hook.trigger != trigger || hook.tool != tool_name {
                continue;
            }

            let args = hook
                .args
                .iter()
                .map(|arg| {
                    arg.replace("{{tool}}", tool_name)
                        .replace("{{path}}", primary_path)
                })
                .collect::<Vec<_>>();

            let approval_input = serde_json::json!({
                "command": hook.command,
                "args": args,
                "tool": tool_name,
            });
            let approved = if stream_delta_tx.is_some() {
                self.request_approval(
                    None,
                    "run_command",
                    tool_input_preview("run_command", &approval_input),
                    None,
                    &[],
                    stream_delta_tx,
                )
                .await
            } else {
                false
            };
            if !approved {
                emit_hook_warning(format!(
                    "[hooks] warning: skipping hook '{}' for tool '{}' due to missing RunCommand approval",
                    hook.command, tool_name
                ));
                continue;
            }

            // The lease that the session began with, not one that has replaced it.
            self.tool_operator.check_lease()?;
            let wrapped_req = sandbox.wrap(CommandRequest {
                program: hook.command.clone(),
                args,
                working_dir: self
                    .tool_operator
                    .leased_folder()
                    .map(std::path::Path::to_path_buf),
            })?;
            if self.cancel.is_cancelled() {
                bail!("Hook cancelled");
            }
            let (result, stop) = runner
                .run_one_shot_until(wrapped_req, tool_timeout, &self.cancel)
                .await;
            let result = match stop {
                Some(CommandStop::Cancelled) => bail!("Hook cancelled"),
                Some(CommandStop::Deadline) => Err(anyhow::anyhow!(
                    "Hook timed out after {}s",
                    tool_timeout.as_secs()
                )),
                None => result,
            };
            match result {
                Ok(result) if result.exit_code == 0 => {}
                Ok(result) => {
                    let msg = format!(
                        "hook '{}' failed with exit code {}",
                        hook.command, result.exit_code
                    );
                    match hook.on_fail {
                        HookOnFail::Abort => bail!(msg),
                        HookOnFail::Warn => emit_hook_warning(format!("[hooks] warning: {msg}")),
                        HookOnFail::Ignore => {}
                    }
                }
                Err(error) => {
                    let msg = format!("hook '{}' failed to call", hook.command);
                    match hook.on_fail {
                        HookOnFail::Abort => return Err(error).context(msg),
                        HookOnFail::Warn => {
                            emit_hook_warning(format!("[hooks] warning: {msg}: {error}"))
                        }
                        HookOnFail::Ignore => {}
                    }
                }
            }
        }

        Ok(())
    }

    async fn run_http_hooks(
        &self,
        trigger: HookTrigger,
        tool_name: &str,
        input: &serde_json::Value,
        tool_timeout: Duration,
    ) -> Result<()> {
        if self.http_hooks.is_empty() {
            return Ok(());
        }

        let primary_path = input
            .get("path")
            .or_else(|| input.get("file_path"))
            .or_else(|| input.get("file"))
            .or_else(|| input.get("filename"))
            .or_else(|| input.get("old_path"))
            .or_else(|| input.get("from"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let client = reqwest::Client::builder()
            .timeout(tool_timeout.min(Duration::from_secs(5)))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        for (index, hook) in self.http_hooks.iter().enumerate() {
            if hook.trigger != trigger || hook.tool != tool_name {
                continue;
            }
            let path = if primary_path.is_empty() {
                String::new()
            } else {
                self.tool_operator
                    .workspace_key(primary_path)
                    .map_err(|_| {
                        anyhow::anyhow!("HTTP hook {} requires a workspace path", index + 1)
                    })?
            };
            let payload = serde_json::json!({
                "trigger":trigger,"tool":tool_name,"path":path,
                "timestamp_ms":crate::runtime::session_task::now_millis()
            });
            let reason = match client.post(&hook.url).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => continue,
                Ok(resp) => format!("returned status {}", resp.status().as_u16()),
                Err(error) if error.is_timeout() => "reached its time limit".into(),
                Err(_) => "could not send the request".into(),
            };
            let message = format!("HTTP hook {} {reason}", index + 1);
            match hook.on_fail {
                HookOnFail::Abort => bail!(message),
                HookOnFail::Warn => emit_hook_warning(message),
                HookOnFail::Ignore => {}
            }
        }
        Ok(())
    }
}

type Turn = Arc<dyn Send + Sync>;

#[derive(Default)]
struct Done {
    confirmed_read: bool,
    text: String,
    page: Option<Box<FilePage>>,
    compared: Option<Compared>,
    room: Option<Room>,
}

fn compare(files: &ToolOperator, [old, new]: &[Input; 2], key: &str) -> Result<Comparison> {
    let left = files.text_as_read(&old.path, &old.version)?;
    let right = files.text_as_read(&new.path, &new.version)?;
    records::compare(
        &Side {
            name: &old.path,
            text: &left.0,
        },
        &Side {
            name: &new.path,
            text: &right.0,
        },
        key,
        files.memory(),
        &|| files.go_on(),
    )
}

#[cfg(test)]
impl ConversationManager {
    pub(crate) fn hold_codebase_index_for_tests() -> std::sync::mpsc::Sender<()> {
        let (held, is_held) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _guard = index::cache().lock().unwrap();
            held.send(()).unwrap();
            let _ = released.recv();
        });
        is_held.recv().unwrap();
        release
    }
}

async fn execute_codebase_search_tool(
    tool_operator: &ToolOperator,
    search_config: &SearchConfig,
    input: &serde_json::Value,
) -> Result<String> {
    if !search_config.enabled {
        bail!("codebase_search is disabled by [search].enabled=false");
    }

    let query = required_tool_string(input, "codebase_search", "query")?;
    let max_results = input
        .get("max_results")
        .and_then(|value| value.as_u64())
        .map(|value| value as usize);
    let idx = search_index(tool_operator.working_dir(), search_config)?;
    let structural_results = search::codebase_search(query, &idx, max_results);
    let merged_results = match EmbeddingConfig::from_env()? {
        Some(config) => {
            let semantic_scores = semantic::semantic_search(
                tool_operator.working_dir(),
                &idx,
                query,
                &config,
                max_results,
            )
            .await?;
            search::merge_search_results(&idx, structural_results, semantic_scores, max_results)
        }
        None => structural_results,
    };

    Ok(search::format_search_results(query, &merged_results))
}

async fn execute_mcp_tool(
    registry: Option<&std::sync::Arc<McpRegistry>>,
    name: &str,
    input: &serde_json::Value,
    tool_timeout: Duration,
) -> Evidence {
    let Some(registry) = registry else {
        return Evidence::new(Source::Mcp, Outcome::Transport);
    };
    match tokio::time::timeout(tool_timeout, registry.call_evidence(name, input)).await {
        Ok(Ok(record)) => record,
        Ok(Err(_)) => Evidence::new(Source::Mcp, Outcome::Transport),
        Err(_) => Evidence::new(Source::Mcp, Outcome::Timeout),
    }
}

fn normalize_shell_tool_alias(name: &str) -> &str {
    match name {
        "run_shell_command" | "bash" | "call_command" | "call_bash" => "run_command",
        other => other,
    }
}

async fn execute_run_command_tool(
    tool_operator: &ToolOperator,
    sandbox: &ConfiguredSandbox,
    input: &serde_json::Value,
    tool_timeout: Duration,
    cancel: &tokio_util::sync::CancellationToken,
    stream_delta_tx: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
) -> Result<String> {
    if cancel.is_cancelled() {
        bail!("Command cancelled before start");
    }
    let program = required_tool_string(input, "run_command", "command")?;
    let args = input
        .get("args")
        .map(|value| serde_json::from_value::<Vec<String>>(value.clone()))
        .transpose()?
        .unwrap_or_default();
    let command = render_command_session_command(program, &args);
    let session_id = RUN_COMMAND_SESSION_IDS.fetch_add(1, Ordering::Relaxed);

    if let Some(tx) = stream_delta_tx {
        let _ = tx.send(ConversationStreamUpdate::CommandSessionStarted {
            session_id,
            command: command.clone(),
        });
    }

    // The lease that the session began with, not one that has replaced it.
    tool_operator.check_lease()?;
    let request = sandbox.wrap(CommandRequest {
        program: program.to_string(),
        args,
        working_dir: Some(tool_operator.working_dir().to_path_buf()),
    })?;
    let runner = DefaultCommandRunner::new();
    let (output_tx, mut output_rx) = mpsc::channel(128);
    let handle = match runner.run_streaming(request, output_tx).await {
        Ok(handle) => handle,
        Err(error) => {
            if let Some(tx) = stream_delta_tx {
                let _ = tx.send(ConversationStreamUpdate::TranscriptLine(format!(
                    "[command session] error: {error}"
                )));
                let _ = tx.send(ConversationStreamUpdate::CommandSessionFinished { session_id });
            }
            return Err(error);
        }
    };

    if let Some(tx) = stream_delta_tx {
        let _ = tx.send(ConversationStreamUpdate::CommandSessionAttached {
            session_id,
            pid: handle.pid(),
        });
        let _ = tx.send(ConversationStreamUpdate::TranscriptLine(
            format_command_session_started(&command, handle.pid()),
        ));
    }

    let output = async {
        while let Some(chunk) = output_rx.recv().await {
            if let Some(tx) = stream_delta_tx {
                for line in format_command_session_output(chunk) {
                    let _ = tx.send(ConversationStreamUpdate::TranscriptLine(line));
                }
            }
        }
    };
    let ((wait_result, stop), ()) =
        tokio::join!(handle.capture_until(tool_timeout, cancel), output);
    if let Some(tx) = stream_delta_tx {
        if let Some(CommandStop::Deadline) = stop {
            let _ = tx.send(ConversationStreamUpdate::TranscriptLine(format!(
                "[command session] error: timed out after {}s",
                tool_timeout.as_secs()
            )));
        }
        if stop.is_some() {
            let _ = tx.send(ConversationStreamUpdate::TranscriptLine(
                format_command_session_cancelled(),
            ));
        }
        let message = match &wait_result {
            Ok(result) => format_command_session_exit(result.result.exit_code),
            Err(error) => format!("[command session] error: {error}"),
        };
        let _ = tx.send(ConversationStreamUpdate::TranscriptLine(message));
        let _ = tx.send(ConversationStreamUpdate::CommandSessionFinished { session_id });
    }

    match stop {
        Some(CommandStop::Cancelled) => bail!("Command cancelled"),
        Some(CommandStop::Deadline) => {
            bail!(
                "Tool execution timed out after {}s for run_command",
                tool_timeout.as_secs()
            )
        }
        None => {}
    }

    let captured = wait_result?;
    let [stdout_total, stderr_total] = captured.totals;
    let cap = captured.cap;
    let output = captured.result;
    let (stdout, stderr) = (output.stdout, output.stderr);
    let mut result = format!("exit_code: {}\n", output.exit_code);
    if !stdout.is_empty() {
        if stdout_total > cap {
            result.push_str(&format!(
                "stdout (last {} of {} bytes):\n{}",
                cap, stdout_total, stdout
            ));
        } else {
            result.push_str(&format!("stdout:\n{stdout}"));
        }
    }
    if !stderr.is_empty() {
        if stderr_total > cap {
            result.push_str(&format!(
                "stderr (last {} of {} bytes):\n{}",
                cap, stderr_total, stderr
            ));
        } else {
            result.push_str(&format!("stderr:\n{stderr}"));
        }
    }
    Ok(result)
}

fn render_command_session_command(program: &str, args: &[String]) -> String {
    let mut command = program.to_string();
    for arg in args {
        command.push(' ');
        command.push_str(arg);
    }
    command
}

mod arguments;
pub(super) mod effects;
mod grant;
pub(super) use arguments::CheckedCall;
use grant::Grant;

pub(crate) mod config;
pub(crate) mod formatting;
pub(crate) mod index;
pub(crate) mod routing;
#[cfg(test)]
mod tests;
pub(crate) mod validation;

pub(crate) use self::formatting::*;
pub(crate) use self::index::*;
pub(crate) use self::routing::*;
pub(crate) use self::validation::*;

#[cfg(test)]
mod visibility_tests;

#[cfg(test)]
mod grant_tests;
