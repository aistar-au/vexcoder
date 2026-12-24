//! Judges a recorded task. Each finding names the first part of the way that went wrong, so that
//! a fault of the runtime is not put down to the model.

use super::envelopes::check;
use super::live_record::{Answer, Call, Record};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

/// The window of the server in all records, and the longest prompt that leaves room to answer.
const WINDOW: u64 = 8_192;
const LONGEST_PROMPT: u64 = 6_656;
pub const CHANGES: [&str; 3] = ["edit_file", "write_file", "apply_patch"];

/// A task: what the model has to be shown, what it has to answer, and the files at the end.
#[derive(Deserialize)]
pub struct Scene {
    pub task: String,
    pub files: Start,
    #[serde(default)]
    pub needed: Vec<String>,
    /// The needed lines as a command prints them. `read_file` puts numbers in front of them.
    pub printed: Option<String>,
    #[serde(default)]
    pub answer: Vec<String>,
    pub files_after: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub rows_after: BTreeMap<String, Vec<Value>>,
    pub only: Option<Vec<String>>,
    /// The command of the test that has to run after the last change.
    pub passes: Option<Vec<String>>,
    /// The file that has to be read again after its first result has left the prompt.
    pub again: Option<String>,
    /// The fewest requests that make the task what it is.
    #[serde(default)]
    pub requests: usize,
    /// So many different commands have to give the same result.
    #[serde(default)]
    pub same_results: usize,
    #[serde(default)]
    pub fault: bool,
    pub max_tokens: Option<u64>,
}

/// The files that the task starts with.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Start {
    Files(BTreeMap<String, String>),
    /// `"source"`: the source of this repository.
    Source(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause {
    Parsing,
    Admission,
    Execution,
    ResultDelivery,
    ContextManagement,
    Inference,
    /// Nothing is wrong, but the hard part of the task did not happen.
    NotExercised,
}

pub struct Judge<'a> {
    pub record: &'a Record,
    pub answers: Vec<Answer>,
    pub calls: Vec<Call>,
    pub findings: Vec<(Cause, String)>,
    /// The room for a cut call went before the call was complete.
    pub room_lost: bool,
}

impl<'a> Judge<'a> {
    pub fn of(record: &'a Record, scene: &Scene) -> Self {
        let protocol = record.protocol();
        let answers: Vec<Answer> = record.requests.iter().map(|x| x.answer(protocol)).collect();
        let calls = record.calls(&answers);
        let mut judge = Self {
            record,
            answers,
            calls,
            findings: Vec::new(),
            room_lost: false,
        };
        judge.names();
        judge.parsing();
        judge.admission();
        judge.execution(scene);
        judge.delivery();
        judge.context();
        judge.cut_call(scene);
        judge.outcome(scene);
        judge.evidence(scene);
        judge.hard_part(scene);
        judge
    }

    pub fn causes(&self) -> HashSet<Cause> {
        self.findings.iter().map(|(cause, _)| *cause).collect()
    }

    pub fn found(&mut self, cause: Cause, text: impl Into<String>) {
        self.findings.push((cause, text.into()));
    }

    fn is_cut(&self, call: &Call) -> bool {
        self.answers.get(call.answer).is_none_or(|a| a.cut)
    }

    fn names(&mut self) {
        let events: Vec<Value> = self.record.envelopes().iter().map(|e| json!(e)).collect();
        if let Err(error) = check(&events) {
            self.found(Cause::ResultDelivery, error);
        }
    }

    fn parsing(&mut self) {
        let sent = self
            .answers
            .iter()
            .flat_map(|a| a.calls.iter().map(|c| (a.cut, c)));
        let sent: Vec<_> = sent.map(|(cut, call)| (cut, call.clone())).collect();
        let mut wrong = Vec::new();
        if sent.len() != self.calls.len() {
            wrong.push(format!("{} calls became {}", sent.len(), self.calls.len()));
        }
        for ((cut, sent), call) in sent.iter().zip(&self.calls) {
            let whole = if sent.arguments.is_empty() {
                "{}"
            } else {
                &sent.arguments
            };
            let same = serde_json::from_str(whole).is_ok_and(|input: Value| input == call.input);
            if !cut && (sent.name != call.name || !same) {
                wrong.push(format!("{} {whole} became {call:?}", sent.name));
            }
        }
        wrong
            .into_iter()
            .for_each(|w| self.found(Cause::Parsing, w));
    }

    fn admission(&mut self) {
        let schemas = self.record.requests[0].schemas();
        let denied = self.record.approvals.iter().filter(|a| !a.approved);
        let denied: HashSet<&str> = denied.map(|a| a.call.as_str()).collect();
        let mut wrong = Vec::new();
        for call in &self.calls {
            if self.is_cut(call) {
                if call.runs + call.results > 0 {
                    wrong.push(format!("a cut call had an effect: {call:?}"));
                }
                continue;
            }
            let fits = schemas
                .get(&call.name)
                .is_some_and(|s| jsonschema::is_valid(s, &call.input));
            let advised = "is not a program name. Send the program as";
            let advised = call.output.as_ref().is_some_and(|o| o.contains(advised));
            let is_denied = denied.contains(call.id.as_str());
            if call.runs > 0 && (!fits || is_denied) {
                wrong.push(format!("ran although it must not: {call:?}"));
            }
            if call.runs == 0 && fits && !advised && !is_denied {
                wrong.push(format!("did not run: {call:?}"));
            }
        }
        wrong
            .into_iter()
            .for_each(|w| self.found(Cause::Admission, w));
    }

    fn execution(&mut self, scene: &Scene) {
        let changes = |call: &Call| {
            let tools = ["run_command", "rename_file"];
            call.runs > 0 && (CHANGES.contains(&&*call.name) || tools.contains(&&*call.name))
        };
        let mut wrong = Vec::new();
        let end = self.record.changed.keys().cloned().collect();
        let states = self.record.requests.iter().map(|x| x.changed_files.clone());
        let mut before = Vec::new();
        for (n, now) in states.chain([end]).enumerate() {
            let by_call = self.calls.iter().any(|c| c.answer + 1 == n && changes(c));
            if now != before && !by_call {
                wrong.push(format!("request {}: files changed without a call", n + 1));
            }
            before = now;
        }
        let mut made = HashSet::new();
        for call in &self.calls {
            if call.runs > 1 || call.results > 1 {
                wrong.push(format!("ran twice: {call:?}"));
            }
            let change = CHANGES.contains(&&*call.name) && call.runs > 0 && !call.failed;
            if change && !made.insert((&call.name, call.input.to_string())) {
                wrong.push(format!("the same change twice: {call:?}"));
            }
            let path = call.input["path"].as_str().unwrap_or_default();
            let next = self.record.requests.get(call.answer + 1);
            let shows = next.is_none_or(|next| next.changed_files.iter().any(|name| name == path));
            let as_before = match &scene.files {
                Start::Files(start) => {
                    let text = call.input["content"].as_str();
                    text.is_none() || start.get(path).map(String::as_str) == text
                }
                Start::Source(_) => true,
            };
            if change && !shows && !as_before {
                wrong.push(format!(
                    "reported as done, but the file is as before: {call:?}"
                ));
            }
        }
        wrong
            .into_iter()
            .for_each(|w| self.found(Cause::Execution, w));
    }

    fn delivery(&mut self) {
        let mut wrong = Vec::new();
        for call in self.calls.iter().filter(|call| !self.is_cut(call)) {
            let next = self.record.requests.get(call.answer + 1);
            if next.is_some_and(|next| next.told(&call.id).is_none()) {
                wrong.push(format!("the next request has no result: {call:?}"));
            }
        }
        wrong
            .into_iter()
            .for_each(|w| self.found(Cause::ResultDelivery, w));
    }

    fn context(&mut self) {
        let task = json!(self.record.task).to_string();
        let task = task.trim_matches('"');
        let first = &self.record.requests[0].request["tools"];
        let last = self.record.requests.len();
        let mut wrong = Vec::new();
        for (n, (sent, answer)) in self.record.requests.iter().zip(&self.answers).enumerate() {
            let n = n + 1;
            if !sent.request["messages"].to_string().contains(task) {
                wrong.push(format!("request {n} has no task"));
            }
            // No call may run after the round limit, so only that request goes without tools.
            let no_tools = n == last && sent.asks_only_for_the_answer();
            if !no_tools && sent.request["tools"] != *first {
                wrong.push(format!("request {n} has other tools"));
            }
            if answer.prompt > LONGEST_PROMPT || answer.prompt + sent.limit() > WINDOW {
                wrong.push(format!("request {n} does not fit: {}", answer.prompt));
            }
        }
        wrong
            .into_iter()
            .for_each(|w| self.found(Cause::ContextManagement, w));
    }

    /// The larger output limit stays until the call that was cut is complete, and no longer.
    fn cut_call(&mut self, scene: &Scene) {
        let Some(cut) = self.answers.iter().position(|a| a.cut) else {
            if scene.max_tokens.is_some() {
                self.found(Cause::NotExercised, "no answer was cut");
            }
            return;
        };
        let Some(tool) = self.answers[cut].calls.last().map(|c| c.name.clone()) else {
            return;
        };
        let limits: Vec<u64> = self.record.requests.iter().map(|x| x.limit()).collect();
        let mut whole = self.answers.iter().skip(cut + 1);
        let whole = whole.position(|a| !a.cut && a.calls.iter().any(|c| c.name == tool));
        let whole = whole.map(|n| n + cut + 1);
        let until = whole.unwrap_or(limits.len() - 1);
        self.room_lost = limits[cut + 1..=until].iter().any(|l| *l <= limits[cut]);
        let mut cause = Cause::Inference;
        if self.room_lost {
            cause = Cause::ContextManagement;
            self.found(cause, format!("the room went early: {limits:?}"));
        }
        let after = whole.map_or(&[][..], |n| &limits[n + 1..]);
        if after.iter().any(|limit| *limit != limits[0]) {
            self.found(
                Cause::ContextManagement,
                format!("the room stayed: {limits:?}"),
            );
        }
        let again = self.calls.iter();
        let again = again.filter(|c| c.answer > cut && c.name == tool && c.runs > 0);
        let good = again.clone().filter(|c| !c.failed).count();
        if (again.count(), good) != (1, 1) {
            self.found(cause, format!("{tool} did not run once in full"));
        }
    }
}
