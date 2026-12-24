//! The rows that cancel the pulse.

use super::compare::Runs;
use super::events::{Event, label};
use super::provider::{Protocol, Step};
use super::surfaces::{Cancel, Run, Script};
use super::{calls, ends, known, row, script, write};
use vexcoder::state::ToolStatus;

const SAVED: &str = "#449, #495: the TUI saves a cancelled pulse as completed";
const DENIED: &str = "Stopped: approval denied for write_file. No file changes were made.";
/// The local API asks the model again in about four of five pulses.
const PULSES: usize = 60;

#[tokio::test(flavor = "multi_thread")]
async fn cancel_after_a_result() {
    let cancelled = Script {
        cancel: Cancel::AfterResult,
        ..script(vec![calls(vec![write("p1")]), Step::Silent])
    };
    row(cancelled, |runs| {
        assert_eq!(ends(&runs.tui), ["complete"]);
        assert_eq!(runs.api.state.outcome, "cancelled");
        let outcome = &mut runs.tui.state.outcome;
        known(outcome, "completed".into(), "cancelled".into(), SAVED);
    })
    .await;
}

/// Known (#495): a cancel also answers the open approval with no. The worker may see that before
/// it is stopped, record a denied call and ask the model again. How far it gets is a matter of
/// time, on the TUI too, so a row takes out exactly these events and looks for a pulse of the
/// local API with a second request.
#[tokio::test(flavor = "multi_thread")]
async fn cancel_before_a_result() {
    // The second request gets no answer, so nothing can follow the denial.
    let cancelled = Script {
        cancel: Cancel::BeforeResult,
        ..script(vec![calls(vec![write("p1")]), Step::Silent])
    };
    for protocol in Protocol::BOTH {
        let mut asked_again = false;
        for _ in 0..PULSES {
            let mut runs = Runs::of(protocol, &cancelled).await;
            assert_eq!(runs.tui.file, None);
            assert_eq!(runs.api.state.outcome, "cancelled");
            let outcome = &mut runs.tui.state.outcome;
            known(outcome, "completed".into(), "cancelled".into(), SAVED);
            take_out_denial(&mut runs.tui);
            asked_again = take_out_denial(&mut runs.api);
            runs.agree();
            if asked_again {
                break;
            }
        }
        assert!(asked_again, "#495: a cancel is no denial now, compare it");
    }
}

/// Returns whether the model was asked again.
fn take_out_denial(run: &mut Run) -> bool {
    let asked = |event: &Event| matches!(event, Event::Approval { .. });
    let approval = run.events.iter().position(asked).unwrap();
    let call = || "call-1".to_string();
    let denial = [
        Event::Status {
            call: call(),
            status: ToolStatus::Cancelled,
        },
        Event::Result {
            call: call(),
            is_error: true,
            output: DENIED.into(),
        },
        Event::Text(DENIED.into()),
    ];
    let after = label(&run.events)[approval + 1..].to_vec();
    assert!(denial.starts_with(&after), "{after:?}");
    let end = ["open", "cancelled", "error", "error"][after.len()];
    assert_eq!(ends(run), [end], "after {after:?}");
    run.events.truncate(approval + 1);
    run.state.calls.as_mut().unwrap()[0].end = "open";
    let asked_again = run.requests.len() == 2;
    run.requests.truncate(1);
    asked_again
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn headless_does_not_report_a_cancel() {
    let silent = script(vec![calls(vec![write("p1")]), Step::Silent]);
    for protocol in Protocol::BOTH {
        let (text, code) = super::surfaces::headless_interrupted(protocol, &silent).await;
        assert_eq!(text, "", "#495: headless reports a cancel now, compare it");
        assert_ne!(code, Some(0));
    }
}
