//! The TUI state, run in this process.

use super::api::TASK_ID;
use super::provider::{Protocol, Provider};
use super::surfaces::{Cancel, LIMIT, Run, Script, TASK, Workspace};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use vexcoder::app::{TaskLayoutState, TaskState, TuiMode, build_facade_runtime, build_runtime};
use vexcoder::config::Config;
use vexcoder::runtime::context::RuntimeContext;
use vexcoder::runtime::frontend::{FrontendAdapter, InputOccurrence};
use vexcoder::runtime::json_handoff::RuntimeEnvelopeNormalizer;
use vexcoder::runtime::mode::RuntimeMode;
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal, UiUpdate};

/// The TUI does not show canonical events. It gets `UiUpdate`s, and these are turned into
/// envelopes by the converter of the runtime that the local API uses, in the same way.
struct Log {
    normalizer: RuntimeEnvelopeNormalizer,
    envelopes: Vec<RuntimeEnvelope>,
}

impl Log {
    fn count(&self, wanted: fn(&RuntimeSignal) -> bool) -> usize {
        let signals = self.envelopes.iter().map(|envelope| &envelope.signal);
        signals.filter(|signal| wanted(signal)).count()
    }
}

struct Recorder {
    tui: TuiMode,
    log: Arc<Mutex<Log>>,
}

impl RuntimeMode for Recorder {
    fn on_user_input(&mut self, input: String, ctx: &mut RuntimeContext) {
        if self.log.lock().unwrap().envelopes.is_empty() {
            let mut log = self.log.lock().unwrap();
            let start = log.normalizer.start_pulse(1, Some(input.clone()));
            log.envelopes.push(start);
        }
        RuntimeMode::on_user_input(&mut self.tui, input, ctx);
    }
    fn on_model_update(&mut self, update: UiUpdate, ctx: &mut RuntimeContext) {
        {
            let mut log = self.log.lock().unwrap();
            let envelopes = log.normalizer.normalize_ui_update(&update, None);
            log.envelopes.extend(envelopes);
        }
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
                    self.provider.request_count() == 2 && {
                        let result = |s: &_| matches!(s, RuntimeSignal::ToolCallCompleted { .. });
                        self.log.lock().unwrap().count(result) > 0
                    }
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
        log.count(|s| matches!(s, RuntimeSignal::PulseEnd { .. })) > 0
            && log.count(|s| matches!(s, RuntimeSignal::Error { .. })) >= self.script.errors
    }
}

pub struct Tui {
    pub run: Run,
    /// `TuiMode` gives no access to its task document. This is what it saves of it.
    pub saved: TaskState,
    /// The only place where the TUI shows the arguments of a call.
    pub layout: TaskLayoutState,
    /// Known wrong arguments, in the order of the calls, with their issue.
    pub arguments: Vec<(Value, &'static str)>,
    /// Text that a failed pulse showed before its error.
    pub said: &'static str,
}

pub async fn tui(protocol: Protocol, script: &Script) -> Tui {
    // The record of files read in a pulse belongs to the process, so one pulse runs at a time.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let space = Workspace::new(protocol, script).await;
    let mut config = Config::load_for_tests(space.dir.path(), None, None).unwrap();
    config.auto_memory.enabled = false;
    config.notes_path = None;
    let log = Arc::new(Mutex::new(Log {
        normalizer: RuntimeEnvelopeNormalizer::new(TASK_ID),
        envelopes: Vec::new(),
    }));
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
    let tui = &runtime.mode.tui;
    let id = tui.current_task_id();
    let envelopes = std::mem::take(&mut log.lock().unwrap().envelopes);
    Tui {
        run: space.finish(envelopes),
        saved: TaskState::load_from_search_dirs_from(space.dir.path(), &id).unwrap(),
        layout: tui.task_layout_state().unwrap(),
        arguments: Vec::new(),
        said: "",
    }
}
