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
#[path = "runtime_integration/effects.rs"]
mod effects;
#[path = "runtime_integration/egress.rs"]
mod egress;
#[path = "runtime_integration/envelopes.rs"]
mod envelopes;
#[path = "runtime_integration/error_codes.rs"]
mod error_codes;
#[path = "runtime_integration/file_pages.rs"]
mod file_pages;
#[path = "runtime_integration/git_pages.rs"]
mod git_pages;
#[path = "runtime_integration/git_tools.rs"]
mod git_tools;
#[path = "runtime_integration/live.rs"]
mod live;
#[path = "runtime_integration/live_hard.rs"]
mod live_hard;
#[path = "runtime_integration/live_judge.rs"]
mod live_judge;
#[path = "runtime_integration/live_outcome.rs"]
mod live_outcome;
#[path = "runtime_integration/live_record.rs"]
mod live_record;
#[path = "runtime_integration/live_relay.rs"]
mod live_relay;
#[path = "runtime_integration/live_run.rs"]
mod live_run;
#[path = "runtime_integration/live_scene.rs"]
mod live_scene;
#[path = "runtime_integration/live_script.rs"]
mod live_script;
#[path = "runtime_integration/policy.rs"]
mod policy;
#[path = "runtime_integration/provider.rs"]
mod provider;
#[path = "runtime_integration/provider_results.rs"]
mod provider_results;
#[path = "runtime_integration/provider_slow.rs"]
mod provider_slow;
#[path = "runtime_integration/readbacks.rs"]
mod readbacks;
#[path = "runtime_integration/removed.rs"]
mod removed;
#[path = "runtime_integration/repair_receipt.rs"]
mod repair_receipt;
#[path = "runtime_integration/repairs.rs"]
mod repairs;
#[path = "runtime_integration/screen.rs"]
mod screen;
#[path = "runtime_integration/screen_tests.rs"]
mod screen_tests;
#[path = "runtime_integration/surfaces.rs"]
mod surfaces;
#[path = "runtime_integration/tui.rs"]
mod tui;
#[path = "runtime_integration/window.rs"]
mod window;

use compare::{Runs, end, kinds};
use envelopes::{document, named};
use provider::{End, Protocol, Step};
use readbacks::told;
use serde_json::json;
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
        window: Some(16384),
        setting: None,
        path_in_url: true,
        http_hooks: false,
        steps,
        approve: true,
        cancel: Cancel::Never,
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
        let sent: Vec<_> = run.requests.iter().map(egress::said).collect();
        // Chat gives its counts at the end, so an answer that was lost has none there.
        if saved.pulses[0].tokens.output == 0 {
            saved.pulses[0].tokens = Default::default();
        }
        saved.id = String::new();
        seen.push((named(&sent), named(&saved), run.file));
    }
    let [(chat, ..), (messages, ..)] = &seen[..] else {
        panic!("not two protocols");
    };
    let requests = |sent: &serde_json::Value| sent.as_array().unwrap().clone();
    assert_eq!(requests(chat).len(), requests(messages).len());
    for (chat, messages) in requests(chat).iter().zip(&requests(messages)) {
        for part in ["system", "turns", "tools", "rest"] {
            assert_eq!(chat[part], messages[part], "what goes out: {part}");
        }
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
                let mut told = told(&run.requests[1]).into_iter();
                let (_, told) = told.find(|(id, _)| id == call).unwrap();
                assert!(told.contains(text), "{name}: {told}");
            }
        }
    })
    .await;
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
        // `agree` compares what the TUI shows with this document.
        assert_ne!(call, Some(&sent));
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
    let lost = Step::Answer(vec![write("p1")], End::Lost);
    row(script(vec![lost]), |runs| {
        assert_eq!(ends(&runs.tui.run), [Pending]);
        assert_eq!(runs.tui.saved.status, TaskStatus::Failed);
        assert_eq!(runs.tui.run.file, None);
        for run in [&runs.tui.run, &runs.api] {
            let kinds = kinds(&run.envelopes);
            let ends = |kind: &&String| ["error", "pulse_end"].contains(&kind.as_str());
            let ends: Vec<_> = kinds.iter().filter(ends).collect();
            assert_eq!(ends, ["error", "pulse_end"], "one end");
        }
    })
    .await;
}
