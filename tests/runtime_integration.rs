//! The same provider stream must give the same pulse on every surface: the TUI state, the local API
//! and headless (REF-05 §6.4). A difference that is known is written out with its issue, and the
//! row fails when it is gone. An approval names no call yet (#453), so that relation is not checked.
//! What each surface gives to compare, always in types of the runtime:
//! - Local API: its `RuntimeEnvelope`s.
//! - TUI: the updates it gets, as envelopes, and the `TaskState` it saves. Its own document is
//!   private, so the names and result texts in it are not checked. The converter that makes the
//!   envelopes is shared with the local API, so its own faults cannot show as a difference.
//! - Headless: its records only.

#[path = "runtime_integration/api.rs"]
mod api;
#[path = "runtime_integration/cancel.rs"]
mod cancel;
#[path = "runtime_integration/compare.rs"]
mod compare;
#[path = "runtime_integration/corrections.rs"]
mod corrections;
#[path = "runtime_integration/envelopes.rs"]
mod envelopes;
#[path = "runtime_integration/provider.rs"]
mod provider;
#[path = "runtime_integration/surfaces.rs"]
mod surfaces;
#[path = "runtime_integration/tui.rs"]
mod tui;

use compare::{Runs, end, kinds};
use envelopes::{check, document, named};
use provider::{End, Protocol, Step};
use serde_json::{Value, json};
use surfaces::{Cancel, Run, Script};
use tui::Tui;
use vexcoder::runtime::{PulseEntry, TaskStatus};
use vexcoder::state::ToolStatus::{self, Cancelled, Complete, Error, Pending};

type Call = (&'static str, &'static str, String);

fn write(id: &'static str) -> Call {
    let arguments = json!({"path": "out.txt", "content": "one\n"});
    (id, "write_file", arguments.to_string())
}

fn read(id: &'static str) -> Call {
    (id, "read_file", json!({"path": "in.txt"}).to_string())
}

fn calls(calls: Vec<Call>) -> Step {
    Step::Answer(calls, End::Calls)
}

fn script(steps: Vec<Step>) -> Script {
    Script {
        window: 16384,
        steps,
        approve: true,
        cancel: Cancel::Never,
        errors: 0,
    }
}

/// The status of each call when the pulse is over.
fn ends(run: &Run) -> Vec<ToolStatus> {
    let doc = document(&run.envelopes);
    let entries = doc.completed_turns[0].entries.iter();
    let status = |entry: &PulseEntry| match entry {
        PulseEntry::ToolCall { status, .. } => Some(status.clone()),
        _ => None,
    };
    entries.filter_map(status).collect()
}

/// Asserts a known difference and then sets the field to what the other surfaces have, so that
/// the rest of the row is still compared.
fn known<T: PartialEq + std::fmt::Debug>(field: &mut T, now: T, others: T, issue: &str) {
    assert_eq!(
        *field, now,
        "{issue}: this difference has changed or is gone"
    );
    *field = others;
}

/// Runs the row on both protocols, takes out what is known, and compares all that is left.
async fn row(script: Script, mut expect: impl FnMut(&mut Runs)) {
    let mut seen = Vec::new();
    for protocol in Protocol::BOTH {
        let mut runs = Runs::of(protocol, &script).await;
        expect(&mut runs);
        runs.agree();
        let Tui { run, mut saved, .. } = runs.tui;
        // The two scripts differ in the tokens that the server reports.
        saved.pulses[0].tokens = Default::default();
        saved.id = String::new();
        seen.push((named(&saved), run.file));
    }
    assert_eq!(seen[0], seen[1], "the two protocols");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_call() {
    row(script(vec![calls(vec![write("p1")])]), |runs| {
        assert_eq!(ends(&runs.tui.run), [Complete]);
        assert_eq!(runs.tui.saved.status, TaskStatus::Ready);
        assert_eq!(runs.tui.saved.pulses[0].changed_files, ["out.txt"]);
        assert_eq!(runs.tui.run.file.as_deref(), Some("one\n"));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_calls_in_one_answer() {
    row(script(vec![calls(vec![read("p1"), write("p2")])]), |runs| {
        assert_eq!(ends(&runs.tui.run), [Complete, Complete]);
        assert_eq!(runs.tui.run.requests.len(), 2);
        // Each result belongs to its own call, in the events and in what the model is told.
        for run in [&runs.tui.run, &runs.api] {
            let entries = &document(&run.envelopes).completed_turns[0].entries;
            let calls = entries.iter().filter_map(|entry| match entry {
                PulseEntry::ToolCall { id, name, .. } => Some((id, name.as_str())),
                _ => None,
            });
            let results = entries.iter().filter_map(|entry| match entry {
                PulseEntry::ToolResult {
                    tool_call_id,
                    output,
                    ..
                } => Some((tool_call_id, output)),
                _ => None,
            });
            let pairs: Vec<_> = calls.zip(results).collect();
            assert_eq!(pairs.len(), 2);
            for ((call, name), (of, output)) in pairs {
                let text = if name == "read_file" {
                    "alpha"
                } else {
                    "Wrote"
                };
                assert_eq!(call, of);
                assert!(output.contains(text), "{name}: {output}");
                let told = told(&run.requests[1], call).unwrap();
                assert!(told.contains(text), "{name}: {told}");
            }
        }
    })
    .await;
}

/// The result that a request gives for this call, in either protocol.
fn told(request: &Value, call: &str) -> Option<String> {
    match request {
        Value::Object(fields) => {
            let mut names = ["tool_call_id", "tool_use_id"].iter();
            if names.any(|name| fields.get(*name).is_some_and(|id| id == call)) {
                return Some(fields["content"].to_string());
            }
            fields.values().find_map(|value| told(value, call))
        }
        Value::Array(items) => items.iter().find_map(|item| told(item, call)),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_arguments() {
    let call = ("p1", "write_file", json!({"path": "out.txt"}).to_string());
    row(script(vec![calls(vec![call])]), |runs| {
        assert_eq!(ends(&runs.tui.run), [Error]);
        assert_eq!(runs.tui.run.file, None);
    })
    .await;
}

/// The runtime gives a field its right name before the tool runs.
#[tokio::test(flavor = "multi_thread")]
async fn corrected_arguments() {
    let sent = json!({"file_path": "out.txt", "content": "one\n"});
    let used = json!({"path": "out.txt", "content": "one\n"});
    let call = ("p1", "write_file", sent.to_string());
    row(script(vec![calls(vec![call])]), |runs| {
        assert_eq!(ends(&runs.tui.run), [Complete]);
        let doc = document(&runs.api.envelopes);
        let call = doc.completed_turns[0].entries.iter().find_map(|e| match e {
            PulseEntry::ToolCall { input, .. } => Some(input),
            _ => None,
        });
        assert_eq!(call, Some(&used));
        let issue = "#449, #495: the TUI keeps the arguments as the model wrote them";
        runs.tui.arguments = vec![(sent.clone(), issue)];
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn denied_call() {
    let denied = Script {
        approve: false,
        ..script(vec![calls(vec![write("p1")])])
    };
    row(denied, |runs| {
        assert_eq!(ends(&runs.tui.run), [Error]);
        assert_eq!(runs.tui.run.file, None);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cut_call_that_works_the_second_time() {
    let cut = "{\"path\": \"out.txt\", \"content\": \"on".to_string();
    let cut = Step::Answer(vec![("p1", "write_file", cut)], End::Limit);
    row(script(vec![cut, calls(vec![write("p2")])]), |runs| {
        assert_eq!(ends(&runs.tui.run), [Cancelled, Complete]);
        let kinds = kinds(&runs.tui.run.envelopes);
        let lines = kinds.iter().filter(|kind| *kind == "transcript_line");
        assert_eq!(lines.count(), 1, "the user is told of the cut call");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_round() {
    let round = |id| calls(vec![read(id)]);
    let steps = vec![round("p1"), round("p2"), round("p3"), round("p4")];
    row(script(steps), |runs| {
        assert_eq!(
            ends(&runs.tui.run),
            [Complete, Complete, Complete, Complete]
        );
        assert_eq!(runs.tui.saved.status, TaskStatus::Failed);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn early_end() {
    // Known (#495): the runtime reports one lost answer as two errors, and the local API sends an
    // end of the pulse for each of them. The TUI run stops only when it has seen both.
    let lost = Script {
        errors: 2,
        ..script(vec![Step::Answer(vec![write("p1")], End::Lost)])
    };
    row(lost, |runs| {
        assert_eq!(ends(&runs.tui.run), [Pending]);
        assert_eq!(runs.tui.saved.status, TaskStatus::Failed);
        assert_eq!(runs.tui.run.file, None);
        for (run, least) in [(&mut runs.tui.run, 2), (&mut runs.api, 1)] {
            let mut kinds = kinds(&run.envelopes);
            let first = kinds.iter().position(|kind| kind == "pulse_end").unwrap();
            let mut late = kinds.split_off(first - 1);
            late.retain(|kind| kind != "transcript_block_complete");
            let ends = late.len() / 2;
            assert_eq!(late, ["error", "pulse_end"].repeat(ends));
            assert!((least..=2).contains(&ends), "#495: {ends} errors now");
            run.envelopes.truncate(first + 1);
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn context_too_small() {
    let small = Script {
        window: 512,
        ..script(vec![])
    };
    for protocol in Protocol::BOTH {
        let mut runs = Runs::of(protocol, &small).await;
        let issue = "#495: the local API never asks the server for its window";
        assert_eq!(runs.tui.run.requests.len(), 0);
        assert_eq!(runs.api.requests.len(), 1, "{issue}");
        let error = &document(&runs.tui.run.envelopes).last_error.unwrap();
        assert!(error.message.starts_with("context_too_small"), "{error:?}");
        assert_eq!(*end(&mut runs.api.envelopes), "completed", "{issue}");
        assert_eq!(*end(&mut runs.tui.run.envelopes), "failed");
        // It ran another pulse, so only the TUI and headless are left to compare.
        runs.api.envelopes = runs.tui.run.envelopes.clone();
        runs.api.requests.clear();
        runs.agree();
    }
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
