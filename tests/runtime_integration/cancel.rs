//! The rows that cancel the pulse.

use super::compare::{Runs, end};
#[cfg(unix)]
use super::provider::Protocol;
use super::provider::Step;
use super::surfaces::{Cancel, Script};
use super::{calls, ends, row, script, write};
use vexcoder::runtime::TaskStatus;
use vexcoder::state::ToolStatus;

/// Every surface says that the pulse was cancelled. The rest of the row is compared as always.
fn cancelled(runs: &mut Runs) {
    assert_eq!(*end(&mut runs.api.envelopes), "cancelled");
    assert_eq!(*end(&mut runs.tui.run.envelopes), "cancelled");
    assert_eq!(runs.tui.saved.status, TaskStatus::Cancelled);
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

/// A cancel is no denial, which ends the call as an error (`denied_call`) and asks the model again.
#[tokio::test(flavor = "multi_thread")]
async fn cancel_before_a_result() {
    let script = Script {
        cancel: Cancel::BeforeResult,
        ..script(vec![calls(vec![write("p1")]), Step::Silent])
    };
    row(script, |runs| {
        cancelled(runs);
        for run in [&runs.tui.run, &runs.api] {
            assert_eq!(ends(run), [ToolStatus::Cancelled]);
            assert_eq!((run.requests.len(), &run.file), (1, &None));
        }
    })
    .await;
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
