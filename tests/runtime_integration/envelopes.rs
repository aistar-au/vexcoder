//! Names, order and task document of `RuntimeEnvelope`s. Only existing types are read here. Before
//! two runs are compared, names become their order of first appearance and times are removed.

use super::provider::Protocol;
use super::{api, calls, read, script, write};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use vexcoder::runtime::{
    ModelBackendKind, PulseOutcome, RuntimeEnvelope, RuntimeSignal, TaskDocument,
    TaskDocumentCondenser, TaskInfo, TaskStatus,
};

const TIMES: [&str; 6] = [
    "emitted_at",
    "started_at",
    "completed_at",
    "duration_ms",
    "updated_at",
    "last_heartbeat",
];

/// Gives each name its order of first appearance, for each kind of name by itself.
#[derive(Default)]
pub struct Names(HashMap<&'static str, Vec<Value>>);

impl Names {
    fn order(&mut self, kind: &'static str, name: &Value) -> Value {
        let seen = self.0.entry(kind).or_default();
        let known = seen.iter().position(|other| other == name);
        let order = known.unwrap_or_else(|| {
            seen.push(name.clone());
            seen.len() - 1
        });
        format!("{kind}-{}", order + 1).into()
    }

    pub fn replace(&mut self, value: &mut Value) {
        match value {
            Value::Object(fields) => self.fields(fields),
            Value::Array(items) => items.iter_mut().for_each(|item| self.replace(item)),
            Value::String(text) if is_call(text) => *value = self.order("call", value),
            _ => {}
        }
    }

    fn fields(&mut self, fields: &mut Map<String, Value>) {
        fields.retain(|key, _| !TIMES.contains(&key.as_str()));
        for (key, value) in fields {
            let kind = match key.as_str() {
                "frame_id" | "parent_frame_id" => "frame",
                "request_id" => "request",
                "step_id" => "step",
                "seq" => "seq",
                _ => {
                    self.replace(value);
                    continue;
                }
            };
            *value = self.order(kind, value);
        }
    }
}

/// The form of a name that the runtime gives to a call.
fn is_call(text: &str) -> bool {
    let hex = |rest: &str| rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_hexdigit());
    text.strip_prefix("tx_").is_some_and(hex)
}

/// Every call name in a value.
pub fn calls_in(value: &Value) -> Vec<String> {
    match value {
        Value::Object(fields) => fields.values().flat_map(calls_in).collect(),
        Value::Array(items) => items.iter().flat_map(calls_in).collect(),
        Value::String(text) if is_call(text) => vec![text.clone()],
        _ => Vec::new(),
    }
}

pub fn named<T: serde::Serialize>(value: &T) -> Value {
    let mut value = serde_json::to_value(value).unwrap();
    Names::default().replace(&mut value);
    value
}

/// The type of each signal, as it is sent.
pub fn kind(envelope: &RuntimeEnvelope) -> String {
    let signal = serde_json::to_value(&envelope.signal).unwrap();
    signal["type"].as_str().unwrap().into()
}

/// The names inside one run: calls, frames and approvals.
pub fn check(envelopes: &[Value]) -> Result<HashSet<String>, String> {
    let mut started: HashMap<String, String> = HashMap::new();
    let (mut blocks, mut frames) = (HashSet::new(), HashSet::new());
    let (mut approvals, mut results) = (HashSet::new(), HashSet::new());
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut last = 0;
    for envelope in envelopes {
        let signal = &envelope["signal"];
        let seq = envelope["seq"].as_u64().unwrap();
        if envelope["task_id"] != envelopes[0]["task_id"] || seq <= last {
            return Err(format!("another task or order: {envelope}"));
        }
        last = seq;
        if !frames.insert(text(&envelope["frame_id"])) {
            return Err(format!("the frame is not new: {envelope}"));
        }
        if signal["block"]["type"] == "tool_call" {
            blocks.insert(text(&signal["block"]["id"]));
        }
        let (call, request) = (text(&signal["tool_call_id"]), text(&envelope["request_id"]));
        let twice = match signal["type"].as_str().unwrap() {
            "tool_call_started" => started.insert(call, text(&envelope["frame_id"])).is_some(),
            "tool_call_completed" | "tool_call_failed" => !results.insert(call),
            "approval_request" if !request.is_empty() => !approvals.insert(request),
            "approval_resolved" => !approvals.contains(&request),
            _ => false,
        };
        if twice {
            return Err(format!("the name is taken or unknown: {envelope}"));
        }
    }
    let calls: HashSet<String> = started.keys().cloned().collect();
    if blocks != calls {
        return Err(format!("blocks {blocks:?}, calls {calls:?}"));
    }
    for envelope in envelopes {
        let signal = &envelope["signal"];
        for name in [&signal["tool_call_id"], &signal["block"]["tool_call_id"]] {
            if !name.is_null() && !calls.contains(&text(name)) {
                return Err(format!("no call has this name: {envelope}"));
            }
        }
        let parent = &envelope["parent_frame_id"];
        let start = started.get(&text(&signal["tool_call_id"]));
        if !parent.is_null() && start != Some(&text(parent)) {
            return Err(format!(
                "the parent is not the start of its call: {envelope}"
            ));
        }
    }
    Ok(calls)
}

/// The task document that the condenser of the runtime makes from the envelopes of one pulse.
pub fn document(envelopes: &[RuntimeEnvelope]) -> TaskDocument {
    let condenser = TaskDocumentCondenser::new();
    let mut doc = condenser.begin_task(TaskInfo {
        id: envelopes[0].task_id.clone(),
        status: TaskStatus::Ready,
        parent_task_id: None,
        agent_id: None,
        worktree_path: None,
        branch_name: None,
        instructions_path: None,
        model_name: String::new(),
        model_backend: ModelBackendKind::LocalRuntime,
        model_url: String::new(),
        started_at_ms: None,
        updated_at_ms: 0,
        last_heartbeat_ms: None,
        active_grants: HashMap::new(),
        next_step_id: 1,
    });
    for envelope in envelopes {
        condenser.apply_runtime_signal(&mut doc, envelope.signal.clone());
        match &envelope.signal {
            RuntimeSignal::PulseStart { input } => {
                let input = input.clone().unwrap();
                condenser.begin_turn(&mut doc, input, 0, Default::default());
            }
            RuntimeSignal::PulseEnd { status, usage, .. } => {
                let outcome = match (status.as_str(), &doc.last_error) {
                    ("completed", None) => PulseOutcome::Completed,
                    ("cancelled", None) => PulseOutcome::Cancelled,
                    ("failed", Some(error)) => PulseOutcome::Failed {
                        message: error.message.clone(),
                    },
                    ("failed", None) if doc.info.status == TaskStatus::MaxTurnsReached => {
                        PulseOutcome::MaxTurnsReached
                    }
                    other => panic!("{other:?}"),
                };
                let usage = usage.clone().unwrap_or_default();
                let tokens = vexcoder::usage::PulseTokens {
                    input: usage.input,
                    output: usage.output,
                    estimated: usage.estimated,
                    cache_creation_input_tokens: usage.cache_creation_input,
                    cache_read_input_tokens: usage.cache_read_input,
                };
                condenser.finish_turn(&mut doc, outcome, tokens, 0);
                break;
            }
            _ => {}
        }
    }
    doc
}

/// The checks must find one wrong name in any place that carries one.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_name_is_found() {
    let two = script(vec![calls(vec![read("p1"), write("p2")])]);
    let run = api::local_api(Protocol::ChatCompat, &two).await;
    let sent: Vec<Value> = run.envelopes.iter().map(|e| json!(e)).collect();
    assert_eq!(check(&sent).unwrap().len(), 2);
    let names =
        ["/tool_call_id", "/block/id", "/block/tool_call_id"].map(|p| format!("/signal{p}"));
    let mut changed = 0;
    for (index, name) in (0..sent.len()).flat_map(|i| names.iter().map(move |n| (i, n))) {
        let mut sent = sent.clone();
        if let Some(call) = sent[index].pointer_mut(name) {
            *call = json!("tx_other");
            assert!(check(&sent).is_err(), "{}", sent[index]);
            changed += 1;
        }
    }
    assert_eq!(changed, 22);
}
