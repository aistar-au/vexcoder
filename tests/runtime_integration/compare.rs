//! The comparison of one script on the surfaces. It uses the types and conversions of the runtime:
//! `RuntimeEnvelope`, `TaskDocument`, `TaskState` and the JSONL export. What a surface cannot show
//! is said where it is taken out.

use super::api::local_api;
use super::envelopes::{calls_in, check, document, kind, named};
use super::known;
use super::provider::Protocol;
use super::surfaces::{Cancel, Headless, Run, Script, headless};
use super::tui::{Tui, tui};
use serde_json::{Value, json};
use vexcoder::app::StepLifecycle;
use vexcoder::export::{ExportFormat, render_task_export};
use vexcoder::runtime::{
    PulseEntry, RuntimeEnvelope, RuntimeSignal, TaskDocumentCondenser, TaskStatus,
};

pub struct Runs {
    pub tui: Tui,
    pub api: Run,
    /// `None` for a cancel, which headless cannot be asked for.
    pub headless: Option<Headless>,
}

/// The status in the first end of the pulse.
pub fn end(envelopes: &mut [RuntimeEnvelope]) -> &mut String {
    let mut ends = envelopes.iter_mut().filter_map(|e| match &mut e.signal {
        RuntimeSignal::PulseEnd { status, .. } => Some(status),
        _ => None,
    });
    ends.next().expect("no end of the pulse")
}

impl Runs {
    pub async fn of(protocol: Protocol, script: &Script) -> Self {
        let (tui, api) = tokio::join!(tui(protocol, script), local_api(protocol, script));
        let headless = match script.cancel {
            Cancel::Never => Some(headless(protocol, script).await),
            _ => None,
        };
        let mut runs = Self { tui, api, headless };
        for run in [&runs.tui.run, &runs.api] {
            let sent: Vec<Value> = run.envelopes.iter().map(|e| json!(e)).collect();
            let calls = check(&sent).unwrap();
            for call in calls_in(&json!(run.requests)) {
                assert!(calls.contains(&call), "only the model knows {call}");
            }
        }
        runs.take_out_answers(script);
        runs
    }

    /// The TUI gets a request for approval with no name, and its answer is no event (#453). So the
    /// name and the answer in the envelopes of the local API have nothing to compare them with.
    fn take_out_answers(&mut self, script: &Script) {
        let is_request = |s: &_| matches!(s, RuntimeSignal::ApprovalRequest { .. });
        let answered = script.cancel != Cancel::BeforeResult;
        let (mut requests, mut answers) = (0, 0);
        for envelope in &self.tui.run.envelopes {
            assert_eq!(envelope.request_id, None, "#453: compare this name");
        }
        self.api.envelopes.retain_mut(|envelope| {
            if is_request(&envelope.signal) {
                requests += 1;
                assert!(envelope.request_id.take().is_some());
            }
            if let RuntimeSignal::ApprovalResolved { approved, .. } = envelope.signal {
                answers += 1;
                assert_eq!(approved, script.approve);
                return false;
            }
            true
        });
        assert_eq!(answers, if answered { requests } else { 0 });
    }

    pub fn agree(&mut self) {
        let (tui, api) = (&self.tui.run, &self.api);
        let lines = |run: &Run| named(&run.envelopes).as_array().unwrap().clone();
        for (tui, api) in lines(tui).iter().zip(&lines(api)) {
            assert_eq!(tui, api, "TUI and local API");
        }
        assert_eq!(tui.envelopes.len(), api.envelopes.len());
        assert_eq!(tui.file, api.file, "TUI and local API");
        assert_eq!(named(&tui.requests), named(&api.requests));
        self.tui_state_agrees();
        self.headless_agrees();
    }

    /// The TUI writes its document by hand. It must be the one that the condenser makes.
    pub fn tui_state_agrees(&mut self) {
        let doc = document(&self.tui.run.envelopes);
        let mut state = TaskDocumentCondenser::new().persistable_snapshot(&doc);
        let saved = &self.tui.saved;
        // Each surface names its task itself.
        state.id = saved.id.clone();
        if *end(&mut self.tui.run.envelopes) == "completed" {
            let (now, shown) = (&mut state.pulses[0], &saved.pulses[0]);
            let answer = format!("{}finished", now.response);
            let issue = "#495: envelopes do not say that the last text is the answer";
            let before = now.response.clone();
            known(&mut now.response, before, answer, issue);
            let issue = "#495: no envelope has the tokens of the pulse";
            assert_ne!(shown.tokens, Default::default());
            known(&mut now.tokens, Default::default(), shown.tokens, issue);
        }
        assert_eq!(named(saved), named(&state), "TUI state");

        let steps = self.tui.layout.timeline_entries.iter();
        let shown: Vec<_> = steps
            .filter(|step| step.lifecycle != StepLifecycle::UserInput)
            .map(|step| step.detail.as_str())
            .collect();
        let calls = doc.completed_turns[0].entries.iter();
        let calls: Vec<_> = calls
            .filter_map(|entry| match entry {
                PulseEntry::ToolCall { name, input, .. } => Some((name, input)),
                _ => None,
            })
            .collect();
        assert_eq!(shown.len(), calls.len());
        for (index, (shown, (name, input))) in shown.iter().zip(calls).enumerate() {
            let shown = shown.strip_prefix(&format!("Tool: {name}\nInput:\n"));
            let mut shown: Value = serde_json::from_str(shown.unwrap()).unwrap();
            if let Some((now, issue)) = self.tui.arguments.get(index) {
                known(&mut shown, now.clone(), input.clone(), issue);
            }
            assert_eq!(shown, *input, "TUI arguments");
        }
    }

    /// Headless shows no envelope and no document, only its records. The export of a saved task
    /// has the same records, so they are compared with the export of the TUI state.
    fn headless_agrees(&self) {
        let Some(Headless { run, code, records }) = &self.headless else {
            return;
        };
        let tui = &self.tui;
        let export = render_task_export(&tui.saved, ExportFormat::Jsonl).unwrap();
        let mut export: Vec<Value> = export
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let [pulse, summary] = &mut export[..] else {
            panic!("not one pulse and one summary: {export:?}");
        };
        // Each surface names its task itself.
        summary["task_id"] = records.last().unwrap()["task_id"].clone();
        if tui.saved.status == TaskStatus::Ready {
            let issue = "#495: the TUI saves a completed pulse as ready, headless as completed";
            let status = &mut summary["status"];
            known(status, json!("Ready"), json!("Completed"), issue);
        } else {
            let issue = "#495: headless writes the error as the answer, the TUI saves no answer";
            let error = document(&tui.run.envelopes).last_error.unwrap().message;
            known(
                &mut pulse["response"],
                json!(tui.said),
                json!(format!("{}{error}", tui.said)),
                issue,
            );
        }
        // Known gap (#495): no field of a record shows a call, its arguments or its result.
        assert_eq!(*records, export, "TUI and headless");
        assert_eq!(tui.run.file, run.file, "TUI and headless");
        assert_eq!(named(&tui.run.requests), named(&run.requests));
        let failed = tui.saved.status != TaskStatus::Ready;
        assert_eq!(*code, Some(i32::from(failed)), "headless exit status");
    }
}

/// The type of each signal, in order.
pub fn kinds(envelopes: &[RuntimeEnvelope]) -> Vec<String> {
    envelopes.iter().map(kind).collect()
}
