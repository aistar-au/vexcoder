//! The TUI state, run in this process.

use super::events::{Event, Log};
use super::provider::{Protocol, Provider};
use super::surfaces::{Call, Cancel, LIMIT, Run, Script, State, TASK, Workspace};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use vexcoder::app::{StepLifecycle, TaskState, TuiMode, build_facade_runtime, build_runtime};
use vexcoder::config::Config;
use vexcoder::runtime::UiUpdate;
use vexcoder::runtime::context::RuntimeContext;
use vexcoder::runtime::frontend::{FrontendAdapter, InputOccurrence};
use vexcoder::runtime::mode::RuntimeMode;

/// Keeps a copy of each update on its way into the TUI.
struct Recorder {
    tui: TuiMode,
    log: Arc<Mutex<Log>>,
}

impl RuntimeMode for Recorder {
    fn on_user_input(&mut self, input: String, ctx: &mut RuntimeContext) {
        RuntimeMode::on_user_input(&mut self.tui, input, ctx);
    }
    fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        self.log.lock().unwrap().update(&update);
        RuntimeMode::on_model_update(&mut self.tui, update, ctx);
    }
    fn on_interrupt(&mut self, ctx: &mut RuntimeContext) {
        RuntimeMode::on_interrupt(&mut self.tui, ctx);
    }
    fn is_pulse_in_progress(&self) -> bool {
        self.tui.is_pulse_in_progress()
    }
}

struct User<'a> {
    script: &'a Script,
    provider: &'a Provider,
    log: Arc<Mutex<Log>>,
    started: Option<Instant>,
    interrupted: bool,
}

fn has_result(log: &Log) -> bool {
    let result = |event: &Event| matches!(event, Event::Result { .. });
    log.events.iter().any(result)
}

impl FrontendAdapter<Recorder> for User<'_> {
    fn poll_user_input(&mut self, mode: &Recorder) -> Option<InputOccurrence> {
        if self.started.is_none() {
            self.started = Some(Instant::now());
            return Some(InputOccurrence::Text(TASK.into()));
        }
        let asked = mode.tui.pending_tool_overlay().is_some();
        let interrupt = !self.interrupted
            && match self.script.cancel {
                Cancel::Never => false,
                Cancel::BeforeResult => asked,
                Cancel::AfterResult => {
                    self.provider.request_count() == 2 && has_result(&self.log.lock().unwrap())
                }
            };
        if interrupt {
            self.interrupted = true;
            return Some(InputOccurrence::Interrupt);
        }
        let answer = if self.script.approve { "1" } else { "3" };
        asked.then(|| InputOccurrence::Text(answer.into()))
    }

    fn render(&mut self, _mode: &Recorder) {}

    fn should_quit(&self) -> bool {
        let late = self.started.is_some_and(|start| start.elapsed() > LIMIT);
        assert!(
            !late,
            "the pulse did not end, or not with the errors of the script"
        );
        let log = self.log.lock().unwrap();
        log.ended && log.errors >= self.script.errors
    }
}

/// The TUI state itself in this process. Its answer to a request is read from the task file and
/// the timeline, because `TuiMode` gives no access to its task document.
pub async fn tui(protocol: Protocol, script: &Script) -> Run {
    // The record of files read in a pulse belongs to the process, so one pulse runs at a time.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let space = Workspace::new(protocol, script).await;
    let mut config = Config::load_for_tests(space.dir.path(), None, None).unwrap();
    config.auto_memory.enabled = false;
    config.notes_path = None;
    let log = Arc::new(Mutex::new(Log::default()));
    let (runtime, _) = build_runtime(config.clone()).unwrap();
    let mode = Recorder {
        tui: runtime.mode,
        log: Arc::clone(&log),
    };
    let (mut runtime, mut ctx, _) = build_facade_runtime(&config, mode).unwrap();
    ctx.populate_local_server_info().await;
    let mut user = User {
        script,
        provider: &space.provider,
        log: Arc::clone(&log),
        started: None,
        interrupted: false,
    };
    runtime.run(&mut user, &mut ctx).await;
    ctx.shutdown_resources().await;
    let state = tui_state(&runtime.mode.tui, space.dir.path());
    let mut log = log.lock().unwrap();
    space.finish(std::mem::take(&mut log.events), state, log.errors)
}

fn tui_state(tui: &TuiMode, dir: &Path) -> State {
    let layout = tui.task_layout_state().unwrap();
    let saved = TaskState::load_from_search_dirs_from(dir, &tui.current_task_id()).unwrap();
    let mut calls = Vec::new();
    for entry in &layout.timeline_entries {
        if entry.lifecycle == StepLifecycle::UserInput {
            continue;
        }
        let detail = entry.detail.strip_prefix("Tool: ").unwrap();
        let (tool, arguments) = detail.split_once("\nInput:\n").unwrap();
        let mut saved_calls = saved.pulses.iter().flat_map(|p| &p.tool_invocations);
        let call = saved_calls.find(|call| call.step_id == entry.step_id);
        let end = match call.unwrap().outcome.as_str() {
            _ if entry.label.ends_with(": not run") => "cancelled",
            "ok" => "complete",
            "pending" => "open",
            _ => "error",
        };
        calls.push(Call {
            tool: tool.into(),
            arguments: serde_json::from_str(arguments).unwrap(),
            end,
        });
    }
    // The TUI keeps the status of the task. After a completed pulse the task is ready again.
    let outcome = match format!("{:?}", saved.status).to_lowercase() {
        ready if ready == "ready" => "completed".into(),
        other => other,
    };
    State {
        calls: Some(calls),
        changed_files: layout.changed_files,
        outcome,
    }
}
