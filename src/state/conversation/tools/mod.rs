use super::admit::Admitted;
use super::comparisons::{COMPARE, Compared, Input};
use super::core::Produced;
use super::history::resolve_history_limits;
use super::{ConversationManager, PulseToolPolicy, ToolApprovalRequest};
use crate::api::client::{canonical_tool_name, is_readonly_tool};
use crate::config::{HookOnFail, HookTrigger, SearchConfig};
use crate::mcp::McpRegistry;
use crate::runtime::UiUpdate;
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::{
    CommandRequest, CommandRunner, ConfiguredSandbox, DefaultCommandRunner, SandboxDriver,
    format_command_session_cancelled, format_command_session_exit, format_command_session_output,
    format_command_session_started,
};
use crate::tool_evidence::{Evidence, Outcome, Source};
use crate::tools::embed::EmbeddingConfig;
use crate::tools::memory::Room;
use crate::tools::records::{self, Comparison, Side};
use crate::tools::search;
use crate::tools::semantic;
use crate::tools::{FilePage, ToolOperator};
use anyhow::{Context, Result, bail};
use reqwest;
use std::sync::Arc;
#[cfg(test)]
use std::sync::LazyLock;
#[cfg(all(test, not(windows)))]
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

use self::config::{append_capped, max_command_output_bytes, read_file_max_lines};
use self::index::{note_changed_file, search_index, stale};
use self::program_call::ProgramCall;

#[cfg(all(test, not(windows)))]
static HOOK_WARNINGS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static RUN_COMMAND_SESSION_IDS: AtomicU64 = AtomicU64::new(1 << 63);

fn emit_hook_warning(message: String) {
    eprintln!("{message}");
    #[cfg(all(test, not(windows)))]
    HOOK_WARNINGS.lock().unwrap().push(message);
}

#[cfg(all(test, not(windows)))]
pub(super) fn take_hook_warnings() -> Vec<String> {
    std::mem::take(&mut *HOOK_WARNINGS.lock().unwrap())
}

impl ConversationManager {
    pub(super) async fn request_tool_approval(
        &self,
        name: &str,
        input: &serde_json::Value,
        stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> bool {
        let Some(tx) = stream_delta_tx else {
            return true;
        };

        let (response_tx, response_rx) = oneshot::channel();
        let request = ToolApprovalRequest {
            tool_name: name.to_string(),
            input_preview: tool_input_preview(name, input),
            response_tx,
        };

        if tx.send(UiUpdate::ToolApprovalRequest(request)).is_err() {
            return false;
        }

        let approved = response_rx.await.unwrap_or(false);
        // A cancel drops the question too. That is no denial.
        self.unless_cancelled().await;
        approved
    }

    #[cfg(test)]
    pub(super) async fn execute_tool_with_timeout_with_updates(
        &self,
        name: &str,
        input: &serde_json::Value,
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> Result<String> {
        self.execute(
            &mut Produced::default(),
            self.admit(name, tool_timeout).await?,
            name,
            input,
            tool_timeout,
            stream_delta_tx,
        )
        .await
    }

    pub(super) async fn execute(
        &self,
        produced: &mut Produced,
        admitted: Option<Admitted>,
        name: &str,
        input: &serde_json::Value,
        tool_timeout: Duration,
        stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> Result<String> {
        let name = canonical_tool_name(name);

        if let Some(reason) = self.client.refused_tool(name) {
            bail!("{reason}");
        }

        // A cursor stands for a file and a place. Hooks and rules get the file.
        let mut place = None;
        let mut named = None;
        if name == "read_file" {
            let (path, start) = self.start_of_read(input, read_file_max_lines())?;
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

        let tool_name = name.to_string();
        self.run_hooks(HookTrigger::PreTool, &tool_name, input, stream_delta_tx)
            .await?;
        self.run_http_hooks(HookTrigger::PreTool, &tool_name, input, tool_timeout)
            .await?;

        let turn;
        let tool_result = if name == "run_command" {
            execute_run_command_tool(
                &self.tool_operator,
                &self.sandbox,
                input,
                tool_timeout,
                stream_delta_tx,
            )
            .await
        } else if produced.compared.is_some() {
            Ok(String::new())
        } else if name == "git_output" {
            self.saved_git_output(input)
        } else if name == "codebase_search" {
            execute_codebase_search_tool(&self.tool_operator, &self.search_config, input).await
        } else if name.starts_with("mcp.") {
            let record =
                execute_mcp_tool(self.mcp_registry.as_ref(), name, input, tool_timeout).await;
            let result = record.as_result();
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
            let task_executor = self.tool_operator.until(move || stop.is_cancelled());
            #[cfg(test)]
            let task_mock_responses = self.mock_tool_operator_responses.clone();

            // The worker and the call both hold the turn. So a cancel, and a call that changes
            // something, wait for a worker that nobody listens to any more, and a cancel also
            // waits until the result of a worker that ended has arrived here.
            turn = self.alone_or_with_readers(name, tool_timeout).await?;
            let running = Arc::clone(&turn);
            let mut task = tokio::task::spawn_blocking(move || {
                let _running = running;
                let mut admitted = admitted;
                let mut kept = |bytes: usize| {
                    let room = admitted.take().map(|admitted| admitted.room);
                    room.map(|mut room| {
                        room.follow(bytes);
                        room
                    })
                };
                #[cfg(test)]
                if let Some(result) = mocked_read(task_mock_responses, &task_name, &task_input) {
                    return Ok(Done {
                        text: result?,
                        ..Done::default()
                    });
                }
                if let Some((path, start)) = place {
                    let page = task_executor.read_page(&path, &start, most)?;
                    return Ok(Done {
                        page: Some(Box::new(page)),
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
                    let room = kept(text.capacity());
                    Done {
                        text,
                        room,
                        ..Done::default()
                    }
                })
            });

            let waiting = task.abort_handle();
            let ended = tokio::time::timeout(tool_timeout, &mut task);
            tokio::pin!(ended);
            let ended = tokio::select! {
                biased;
                ended = &mut ended => ended,
                _ = self.cancel.cancelled() => {
                    // Stops it only while it still waits for its thread.
                    waiting.abort();
                    ended.await
                }
            };
            match ended {
                Ok(join_result) => match join_result {
                    Ok(result) => result.map(|done| {
                        produced.room = done.room;
                        produced.compared = done.compared;
                        let shown = done.page.as_ref().map(|page| page.text());
                        produced.page = done.page;
                        shown.unwrap_or(done.text)
                    }),
                    Err(join_error) if join_error.is_cancelled() => {
                        // It never ran, and the cancel waits for the turn.
                        drop(turn);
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
        };

        // After a cancel the result is recorded, and nothing new starts.
        if tool_result.is_ok() && !self.cancel.is_cancelled() {
            self.run_hooks(HookTrigger::PostTool, &tool_name, input, stream_delta_tx)
                .await?;
            self.run_http_hooks(HookTrigger::PostTool, &tool_name, input, tool_timeout)
                .await?;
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
        stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> Result<()> {
        if self.hooks.is_empty() {
            return Ok(());
        }

        let primary_path = input
            .get("path")
            .or_else(|| input.get("old_path"))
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
                self.request_tool_approval("run_command", &approval_input, stream_delta_tx)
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

            let wrapped_req = sandbox.wrap(CommandRequest {
                program: hook.command.clone(),
                args,
                working_dir: None,
            })?;
            match runner.run_one_shot(wrapped_req).await {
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
            .or_else(|| input.get("old_path"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let timestamp_ms = crate::runtime::session_task::now_millis();
        let hook_timeout = tool_timeout.min(Duration::from_secs(5));
        let client = reqwest::Client::builder().timeout(hook_timeout).build()?;

        for hook in &self.http_hooks {
            if hook.trigger != trigger || hook.tool != tool_name {
                continue;
            }

            let payload = serde_json::json!({
                "trigger": hook.trigger,
                "tool": tool_name,
                "path": primary_path,
                "timestamp_ms": timestamp_ms,
            });

            match client.post(&hook.url).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => {}
                Ok(resp) => {
                    let msg = format!(
                        "http_hook '{}' responded with status {}",
                        hook.url,
                        resp.status()
                    );
                    match hook.on_fail {
                        HookOnFail::Abort => bail!(msg),
                        HookOnFail::Warn => {
                            emit_hook_warning(format!("[http_hooks] warning: {msg}"))
                        }
                        HookOnFail::Ignore => {}
                    }
                }
                Err(e) => {
                    let msg = if e.is_timeout() {
                        format!(
                            "http_hook '{}' timed out after {}ms",
                            hook.url,
                            hook_timeout.as_millis()
                        )
                    } else {
                        format!("http_hook '{}' failed to send: {e}", hook.url)
                    };
                    match hook.on_fail {
                        HookOnFail::Abort => bail!(msg),
                        HookOnFail::Warn => {
                            emit_hook_warning(format!("[http_hooks] warning: {msg}"))
                        }
                        HookOnFail::Ignore => {}
                    }
                }
            }
        }

        Ok(())
    }
}

/// A place among the calls that read, or the only one. It ends with its last holder.
type Turn = Arc<dyn Send + Sync>;

/// What a worker gives back.
#[derive(Default)]
struct Done {
    text: String,
    page: Option<Box<FilePage>>,
    compared: Option<Compared>,
    room: Option<Room>,
}

/// A saved result is in memory already, and a file was just read.
fn text_of<'a>(input: &'a Input, file: &'a Option<(String, Room)>) -> &'a str {
    match (input, file) {
        (Input::Saved { text, .. }, _) | (_, Some((text, _))) => text,
        (Input::File { .. }, None) => "",
    }
}

/// Reads both inputs as they were when the task got them.
fn compare(files: &ToolOperator, inputs: &[Input; 2], key: &str) -> Result<Comparison> {
    let read = |input: &Input| match input {
        Input::File { path, version } => files.text_as_read(path, version).map(Some),
        Input::Saved { .. } => Ok(None),
    };
    let name = |input: &Input| match input {
        Input::File { path: name, .. } | Input::Saved { name, .. } => name.clone(),
    };
    let (left, right) = (read(&inputs[0])?, read(&inputs[1])?);
    let (old, new) = (name(&inputs[0]), name(&inputs[1]));
    records::compare(
        &Side {
            name: &old,
            text: text_of(&inputs[0], &left),
        },
        &Side {
            name: &new,
            text: text_of(&inputs[1], &right),
        },
        key,
        files.memory(),
        &|| files.go_on(),
    )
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
    let (idx, structural_results) = search_index(tool_operator, search_config, query, max_results);
    let merged_results = match EmbeddingConfig::from_env()? {
        Some(config) => {
            let root = tool_operator.working_dir();
            let semantic_scores =
                semantic::semantic_search(root, &idx, query, &config, max_results).await?;
            let mut merged = search::merge_search_results(
                &idx,
                structural_results,
                semantic_scores,
                max_results,
            );
            // The scores took a while, and they name chunks that the first hits did not have.
            let changed = stale(root, search_config, &idx, &merged);
            merged.retain(|hit| !changed.contains(&hit.path));
            merged
        }
        None => structural_results,
    };

    Ok(search::format_search_results(query, &merged_results))
}

#[cfg(test)]
pub(crate) async fn codebase_search_for_tests(
    files: &ToolOperator,
    settings: &SearchConfig,
    input: &serde_json::Value,
) -> Result<String> {
    execute_codebase_search_tool(files, settings, input).await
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

/// What `git apply` means by a corrupt patch. Its own words name only a line of the patch.
const CORRUPT_PATCH: &str = "\nThe numbers in an @@ line do not fit the lines below it, or the last line \
of the patch has no line end. Add a line end to the patch file and use git apply --recount, or send \
the diff to apply_patch, which needs neither.\n";

async fn execute_run_command_tool(
    tool_operator: &ToolOperator,
    sandbox: &ConfiguredSandbox,
    input: &serde_json::Value,
    tool_timeout: Duration,
    stream_delta_tx: Option<&mpsc::UnboundedSender<UiUpdate>>,
) -> Result<String> {
    let ProgramCall {
        program,
        args,
        shell,
    } = ProgramCall::read(input)?;
    let command = render_command_session_command(program, &args);
    let session_id = RUN_COMMAND_SESSION_IDS.fetch_add(1, Ordering::Relaxed);

    if let Some(tx) = stream_delta_tx {
        let _ = tx.send(UiUpdate::CommandSessionStarted {
            session_id,
            command: command.clone(),
        });
    }

    let working_dir = tool_operator.working_dir().to_path_buf();
    let request = sandbox.wrap(if shell {
        crate::runtime::command::shell_command_request(program.to_string(), working_dir)
    } else {
        CommandRequest {
            program: program.to_string(),
            args,
            working_dir: Some(working_dir),
        }
    })?;
    let runner = DefaultCommandRunner::new();
    let (output_tx, mut output_rx) = mpsc::channel(128);
    let mut handle = match runner.run_streaming(request, output_tx).await {
        Ok(handle) => handle,
        Err(error) => {
            if let Some(tx) = stream_delta_tx {
                send_line(tx, format!("[command session] error: {error}"));
                let _ = tx.send(UiUpdate::CommandSessionFinished { session_id });
            }
            return Err(error);
        }
    };

    if let Some(tx) = stream_delta_tx {
        let _ = tx.send(UiUpdate::CommandSessionAttached {
            session_id,
            pid: handle.pid(),
        });
        send_line(tx, format_command_session_started(&command, handle.pid()));
    }

    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut stdout_total: usize = 0;
    let mut stderr_total: usize = 0;
    let cap = max_command_output_bytes();
    let mut timed_out = false;
    let sleep = tokio::time::sleep(tool_timeout);
    tokio::pin!(sleep);

    loop {
        tokio::select! {
            _ = &mut sleep, if !timed_out => {
                timed_out = true;
                let _ = handle.cancel();
            }
            chunk = output_rx.recv() => {
                match chunk {
                    Some(chunk) => {
                        match &chunk.stream {
                            crate::runtime::StreamKind::Stdout => {
                                stdout_total += chunk.text.len();
                                append_capped(&mut stdout, &chunk.text, cap);
                            }
                            crate::runtime::StreamKind::Stderr => {
                                stderr_total += chunk.text.len();
                                append_capped(&mut stderr, &chunk.text, cap);
                            }
                        }
                        if let Some(tx) = stream_delta_tx {
                            for line in format_command_session_output(chunk) {
                                send_line(tx, line);
                            }
                        }
                    }
                    None => break,
                }
            }
        }
    }

    let wait_result = handle.wait().await;
    if let Some(tx) = stream_delta_tx {
        match &wait_result {
            Ok(result) if timed_out => {
                send_line(
                    tx,
                    format!(
                        "[command session] error: timed out after {}s",
                        tool_timeout.as_secs()
                    ),
                );
                send_line(tx, format_command_session_cancelled());
                send_line(tx, format_command_session_exit(result.exit_code));
            }
            Ok(result) => {
                send_line(tx, format_command_session_exit(result.exit_code));
            }
            Err(error) => {
                send_line(tx, format!("[command session] error: {error}"));
            }
        }
        let _ = tx.send(UiUpdate::CommandSessionFinished { session_id });
    }

    if timed_out {
        return Err(anyhow::anyhow!(
            "Tool execution timed out after {}s for run_command",
            tool_timeout.as_secs()
        ));
    }

    let output = wait_result?;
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
    if output.exit_code != 0 && stderr.contains("corrupt patch at ") {
        result.push_str(CORRUPT_PATCH);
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

pub(crate) mod arguments;
pub(crate) mod config;
pub(crate) mod formatting;
pub(crate) mod index;
mod program_call;
pub(crate) mod routing;
#[cfg(test)]
mod tests;
pub(crate) mod validation;

pub(crate) use self::arguments::check_arguments;
pub(crate) use self::formatting::*;
pub(crate) use self::index::*;
pub(crate) use self::routing::*;
pub(crate) use self::validation::*;

/// A line of a running command. It is shown, and it is not in the document of the conversation.
fn send_line(tx: &mpsc::UnboundedSender<UiUpdate>, line: String) {
    let signal = Box::new(RuntimeSignal::TranscriptLine { line });
    let _ = tx.send(UiUpdate::Signal(signal));
}

#[cfg(test)]
mod native_git_cases;
