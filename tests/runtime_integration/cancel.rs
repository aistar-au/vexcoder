//! The rows that cancel the pulse.

use super::compare::{Runs, end, kinds};
use super::envelopes::named;
use super::provider::{Protocol, Step};
use super::surfaces::{Cancel, Run, Script};
use super::{calls, ends, known, row, script, write};
use vexcoder::runtime::TaskStatus;
use vexcoder::state::ToolStatus;

/// The local API asks the model again in about four of five pulses.
const PULSES: usize = 60;

/// Known (#449, #495): `UiUpdate::PulseComplete` does not say that the pulse was cancelled, and the
/// TUI saves it as completed.
fn cancelled(runs: &mut Runs) {
    let issue = "#449, #495: the TUI knows that the pulse was cancelled";
    assert_eq!(*end(&mut runs.api.envelopes), "cancelled");
    let status = end(&mut runs.tui.run.envelopes);
    known(status, "completed".into(), "cancelled".into(), issue);
    let status = &mut runs.tui.saved.status;
    known(status, TaskStatus::Ready, TaskStatus::Cancelled, issue);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_after_a_result() {
    let script = Script {
        cancel: Cancel::AfterResult,
        ..script(vec![calls(vec![write("p1")]), Step::Silent])
    };
    row(script, |runs| {
        assert_eq!(ends(&runs.tui.run), [ToolStatus::Complete]);
        cancelled(runs);
    })
    .await;
}

/// Known (#495): a cancel also answers the open approval with no. The worker may see that before
/// it is stopped, record a denied call and ask the model again. How far it gets is a matter of
/// time, on the TUI too. What follows the approval must be the start of what follows a denial.
///
/// Until the TUI applies the signals of the conversation, this row can fail now and then with "TUI
/// state": the TUI leaves out text that comes after a cancel, and its events have that text.
#[tokio::test(flavor = "multi_thread")]
async fn cancel_before_a_result() {
    // The second request gets no answer, so nothing can follow the denial.
    let cancel = Script {
        cancel: Cancel::BeforeResult,
        ..script(vec![calls(vec![write("p1")]), Step::Silent])
    };
    let denied = Script {
        approve: false,
        ..script(vec![calls(vec![write("p1")])])
    };
    for protocol in Protocol::BOTH {
        let denied = Runs::of(protocol, &denied).await.tui.run;
        let mut asked_again = false;
        for _ in 0..PULSES {
            let mut runs = Runs::of(protocol, &cancel).await;
            assert_eq!(runs.tui.run.file, None);
            cancelled(&mut runs);
            // The state of each surface must fit its own events, also when they go on.
            runs.tui_state_agrees();
            take_out_denial(&mut runs.tui.run, &denied);
            asked_again = take_out_denial(&mut runs.api, &denied);
            assert_eq!(named(&runs.tui.run.envelopes), named(&runs.api.envelopes));
            assert_eq!(named(&runs.tui.run.requests), named(&runs.api.requests));
            assert_eq!(runs.api.file, None);
            if asked_again {
                break;
            }
        }
        assert!(asked_again, "#495: a cancel is no denial now, compare it");
    }
}

/// Returns whether the model was asked again.
fn take_out_denial(run: &mut Run, denied: &Run) -> bool {
    let last = run.envelopes.pop().unwrap();
    let (events, denial) = (named(&run.envelopes), named(&denied.envelopes));
    let events = events.as_array().unwrap();
    assert!(denial.as_array().unwrap().starts_with(events), "{events:?}");
    let kinds = kinds(&run.envelopes);
    let approval = kinds.iter().position(|kind| kind == "approval_request");
    run.envelopes.truncate(approval.unwrap() + 1);
    run.envelopes.push(last);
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
