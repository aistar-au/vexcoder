//! The same provider stream must give the same pulse on every surface: the TUI state, the local API
//! and headless (REF-05 §6.4). A difference that is known is written out with its issue, and the
//! row fails when it is gone. An approval names no call yet (#453), so that relation is not checked.

#[path = "runtime_integration/api.rs"]
mod api;
#[path = "runtime_integration/cancel.rs"]
mod cancel;
#[path = "runtime_integration/compare.rs"]
mod compare;
#[path = "runtime_integration/events.rs"]
mod events;
#[path = "runtime_integration/provider.rs"]
mod provider;
#[path = "runtime_integration/surfaces.rs"]
mod surfaces;
#[path = "runtime_integration/tui.rs"]
mod tui;

use compare::{Runs, check_envelopes};
use events::{Event, check_call_names, label};
use provider::{End, Protocol, Step};
use serde_json::{Value, json};
use surfaces::{Cancel, Script};
use vexcoder::state::ToolStatus;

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

/// The ends of the calls, in order.
fn ends(run: &surfaces::Run) -> Vec<&'static str> {
    run.state.calls.iter().flatten().map(|c| c.end).collect()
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
        seen.push((label(&runs.tui.events), runs.tui.state, runs.tui.file));
    }
    assert_eq!(seen[0], seen[1], "the two protocols");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_call() {
    row(script(vec![calls(vec![write("p1")])]), |runs| {
        assert_eq!(ends(&runs.tui), ["complete"]);
        assert_eq!(runs.tui.state.outcome, "completed");
        assert_eq!(runs.tui.state.changed_files, ["out.txt"]);
        assert_eq!(runs.tui.file.as_deref(), Some("one\n"));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_calls_in_one_answer() {
    row(script(vec![calls(vec![read("p1"), write("p2")])]), |runs| {
        assert_eq!(ends(&runs.tui), ["complete", "complete"]);
        assert_eq!(runs.tui.requests.len(), 2);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_arguments() {
    let call = ("p1", "write_file", json!({"path": "out.txt"}).to_string());
    row(script(vec![calls(vec![call])]), |runs| {
        assert_eq!(ends(&runs.tui), ["error"]);
        assert_eq!(runs.tui.file, None);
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
        assert_eq!(ends(&runs.tui), ["complete"]);
        let call = &mut runs.tui.state.calls.as_mut().unwrap()[0];
        let issue = "#449, #495: the TUI keeps the arguments as the model wrote them";
        known(&mut call.arguments, sent.clone(), used.clone(), issue);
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
        assert_eq!(ends(&runs.tui), ["error"]);
        assert_eq!(runs.tui.file, None);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cut_call_that_works_the_second_time() {
    let cut = "{\"path\": \"out.txt\", \"content\": \"on".to_string();
    let cut = Step::Answer(vec![("p1", "write_file", cut)], End::Limit);
    row(script(vec![cut, calls(vec![write("p2")])]), |runs| {
        assert_eq!(ends(&runs.tui), ["cancelled", "complete"]);
        let events = label(&runs.tui.events);
        assert!(events.contains(&Event::Status {
            call: "call-1".into(),
            status: ToolStatus::Cancelled,
        }));
        let lines = events.iter().filter(|e| matches!(e, Event::Line(_)));
        assert_eq!(lines.count(), 1, "the user is told of the cut call");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_round() {
    let round = |id| calls(vec![read(id)]);
    let steps = vec![round("p1"), round("p2"), round("p3"), round("p4")];
    row(script(steps), |runs| {
        assert_eq!(ends(&runs.tui), ["complete"; 4]);
        assert_eq!(runs.tui.state.outcome, "failed");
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
        assert_eq!(ends(&runs.tui), ["open"]);
        assert_eq!(runs.tui.state.outcome, "failed");
        assert_eq!(runs.tui.file, None);
        assert_eq!(runs.tui.errors, 2);
        assert!((1..=2).contains(&runs.api.errors));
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
        assert_eq!(runs.tui.requests.len(), 0);
        assert_eq!(runs.api.requests.len(), 1, "{issue}");
        let [Event::Error(error)] = &runs.tui.events[..] else {
            panic!("{:?}", runs.tui.events);
        };
        assert!(error.starts_with("context_too_small"), "{error}");
        assert_eq!(runs.api.events, [Event::Text("finished".into())], "{issue}");
        let outcome = &mut runs.api.state.outcome;
        known(outcome, "completed".into(), "failed".into(), issue);
        runs.api.events = runs.tui.events.clone();
        runs.api.requests.clear();
        runs.agree();
    }
}

/// The checks must find one wrong name in any place that carries one.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_name_is_found() {
    let two = script(vec![calls(vec![read("p1"), write("p2")])]);
    let (run, envelopes) = api::local_api(Protocol::ChatCompat, &two).await;
    let mut changed = 0;
    for index in 0..run.events.len() {
        let mut events = run.events.clone();
        if let Some(call) = events[index].call_mut() {
            *call = "tx_other".into();
            assert!(check_call_names(&events).is_err(), "{:?}", events[index]);
            changed += 1;
        }
    }
    assert_eq!(changed, 11);
    let wire: Vec<Value> = envelopes.iter().map(|e| json!(e)).collect();
    check_envelopes(&wire).unwrap();
    let names =
        ["/tool_call_id", "/block/id", "/block/tool_call_id"].map(|p| format!("/signal{p}"));
    let mut changed = 0;
    for (index, name) in (0..wire.len()).flat_map(|i| names.iter().map(move |n| (i, n))) {
        let mut wire = wire.clone();
        if let Some(call) = wire[index].pointer_mut(name) {
            *call = json!("tx_other");
            assert!(check_envelopes(&wire).is_err(), "{}", wire[index]);
            changed += 1;
        }
    }
    assert!(changed > 11);
}
