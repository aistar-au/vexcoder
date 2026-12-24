//! The checks inside one run and the comparison between runs.

use super::api::local_api;
use super::events::{Event, Labels, check_call_names, label};
use super::provider::{Protocol, told};
use super::surfaces::{Call, Cancel, Headless, Run, Script, State, headless};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal};
use vexcoder::state::ToolStatus;

/// The state a client of the local API has when the pulse is over.
pub fn state_of(events: &[Event], envelopes: &[RuntimeEnvelope]) -> State {
    let mut calls: Vec<(String, Call)> = Vec::new();
    for event in events {
        if let Event::Start {
            call,
            tool,
            arguments,
        } = event
        {
            let new = Call {
                tool: tool.clone(),
                arguments: arguments.clone(),
                end: "open",
            };
            calls.push((call.clone(), new));
            continue;
        }
        let name = event.call();
        // A name that no call has is reported by `check_call_names`.
        let mut named = calls
            .iter_mut()
            .filter(|(call, _)| Some(call) == name.as_ref());
        let Some((_, call)) = named.next() else {
            continue;
        };
        match event {
            Event::Arguments { arguments, .. } => call.arguments = arguments.clone(),
            Event::Status { status, .. } if *status == ToolStatus::Cancelled => {
                call.end = "cancelled";
            }
            Event::Result { is_error: true, .. } => call.end = "error",
            Event::Result { .. } => call.end = "complete",
            _ => {}
        }
    }
    let mut ends = envelopes.iter().filter_map(|e| match &e.signal {
        RuntimeSignal::PulseEnd {
            status,
            changed_files,
            ..
        } => Some((status.clone(), changed_files.clone())),
        _ => None,
    });
    let (outcome, changed_files) = ends.next().expect("the local API sent no end of the pulse");
    State {
        calls: Some(calls.into_iter().map(|(_, call)| call).collect()),
        changed_files,
        outcome,
    }
}

/// The same relations in the envelopes as they are sent: calls, frames and approvals.
pub fn check_envelopes(envelopes: &[Value]) -> Result<(), String> {
    let mut started: HashMap<String, String> = HashMap::new();
    let mut blocks = HashSet::new();
    let mut frames = HashSet::new();
    let mut approvals = HashSet::new();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    for envelope in envelopes {
        let signal = &envelope["signal"];
        if envelope["task_id"] != envelopes[0]["task_id"] {
            return Err(format!("another task: {envelope}"));
        }
        if !frames.insert(text(&envelope["frame_id"])) {
            return Err(format!("the frame is not new: {envelope}"));
        }
        if signal["type"] == "tool_call_started" {
            let (call, frame) = (text(&signal["tool_call_id"]), text(&envelope["frame_id"]));
            if started.insert(call, frame).is_some() {
                return Err(format!("two calls share a name: {envelope}"));
            }
        }
        if signal["block"]["type"] == "tool_call" {
            blocks.insert(text(&signal["block"]["id"]));
        }
        let request = text(&envelope["request_id"]);
        match signal["type"].as_str() {
            Some("approval_request") if !approvals.insert(request.clone()) => {
                return Err(format!("two approvals share a name: {envelope}"));
            }
            Some("approval_resolved") if !approvals.contains(&request) => {
                return Err(format!("no approval has this name: {envelope}"));
            }
            _ => {}
        }
    }
    if blocks != started.keys().cloned().collect() {
        return Err(format!("blocks {blocks:?}, calls {started:?}"));
    }
    for envelope in envelopes {
        let signal = &envelope["signal"];
        for named in [&signal["tool_call_id"], &signal["block"]["tool_call_id"]] {
            if !named.is_null() && !started.contains_key(&text(named)) {
                return Err(format!("no call has this name: {envelope}"));
            }
        }
        let parent = &envelope["parent_frame_id"];
        let frame = started.get(&text(&signal["tool_call_id"]));
        if !parent.is_null() && frame != Some(&text(parent)) {
            return Err(format!(
                "the parent is not the start of its call: {envelope}"
            ));
        }
    }
    Ok(())
}

/// One script on the surfaces that can play it.
pub struct Runs {
    pub protocol: Protocol,
    pub tui: Run,
    pub api: Run,
    pub envelopes: Vec<RuntimeEnvelope>,
    /// `None` for a cancel, which headless cannot be asked for.
    pub headless: Option<Headless>,
}

impl Runs {
    pub async fn of(protocol: Protocol, script: &Script) -> Self {
        let (tui, (api, envelopes)) = tokio::join!(
            super::tui::tui(protocol, script),
            local_api(protocol, script)
        );
        let headless = match script.cancel {
            Cancel::Never => Some(headless(protocol, script).await),
            _ => None,
        };
        Self {
            protocol,
            tui,
            api,
            envelopes,
            headless,
        }
    }

    /// What the model was told in each request, with labels in place of names.
    fn told(&self, run: &Run) -> Vec<Vec<(String, String, Value)>> {
        let mut labels = Labels::default();
        let mut label = |(id, tool, value): (String, String, Value)| (labels.of(&id), tool, value);
        let requests = run.requests.iter();
        requests
            .map(|request| {
                told(self.protocol, request)
                    .into_iter()
                    .map(&mut label)
                    .collect()
            })
            .collect()
    }

    pub fn agree(&self) {
        let (tui, api) = (&self.tui, &self.api);
        for run in [tui, api] {
            check_call_names(&run.events).unwrap();
            let named: HashSet<_> = run.events.iter().filter_map(Event::call).collect();
            for (id, ..) in run.requests.iter().flat_map(|r| told(self.protocol, r)) {
                assert!(
                    named.contains(&id),
                    "the model was told of {id}, no event was"
                );
            }
        }
        let wire: Vec<_> = self.envelopes.iter().map(|e| json!(e)).collect();
        check_envelopes(&wire).unwrap();
        assert_eq!(label(&tui.events), label(&api.events), "TUI and local API");
        assert_eq!(tui.state, api.state, "TUI and local API");
        assert_eq!(tui.file, api.file, "TUI and local API");
        assert_eq!(self.told(tui), self.told(api), "TUI and local API");

        let Some(Headless { run, code, records }) = &self.headless else {
            return;
        };
        let state = State {
            calls: None,
            ..tui.state.clone()
        };
        assert_eq!(state, run.state, "TUI and headless");
        assert_eq!(tui.file, run.file, "TUI and headless");
        assert_eq!(self.told(tui), self.told(run), "TUI and headless");
        let exit = i32::from(run.state.outcome != "completed");
        assert_eq!(*code, Some(exit), "headless exit status");
        let said = tui.events.iter().filter_map(|event| match event {
            Event::Text(text) | Event::Error(text) => Some(text.as_str()),
            _ => None,
        });
        assert_eq!(records[0]["response"], said.collect::<String>());
        // Known gap (#495): a record has no field for the calls of the pulse, so a refused, a
        // denied and a cut call are not shown.
        let fields: Vec<_> = records[0].as_object().unwrap().keys().collect();
        let known = [
            "changed_files",
            "command_history",
            "input",
            "instructions_path",
            "pulse",
            "response",
            "tokens",
        ];
        assert_eq!(
            fields, known,
            "#495: headless shows more, so compare it too"
        );
        assert_eq!(records.len(), 2, "one pulse and the summary");
    }
}
