//! A cancel at exact points of a tool call (REF-04 sections 6 and 7.5). A lock, a channel or the
//! next request to the model decides the order, never a length of time.
//!
//! After each of them the runtime's document, the events a client gets, the next request to the
//! model and the file must agree about the call.
//!
//! One order has no test: a cancel while the file itself is being written. No lock or channel of
//! the file tool can hold a write half done.

use super::*;
use crate::state::{StreamBlock, ToolStatus, hold_codebase_index_for_tests};
use client::{By, Followed};
use round::CancelAtEof;
use std::panic::{AssertUnwindSafe, catch_unwind};
use tokio::task::{spawn_blocking, yield_now};

mod client;

/// What the model is told of a call that the user refused, and of one that the cancel stopped.
const DENIED: &str = "Stopped: approval denied";
const UNRUN: &str = "Cancelled before execution";

/// Runs a test for each protocol, whether or not it fails for the other. There is one thread for
/// the tasks and one for the file tools, which both take their work in order.
fn run<F: Future<Output = ()>>(test: impl Fn(ModelProtocol) -> F) {
    let failed = PROTOCOLS.into_iter().filter(|&protocol| {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = runtime.enable_all().max_blocking_threads(1).build();
        let test = AssertUnwindSafe(|| runtime.unwrap().block_on(test(protocol)));
        catch_unwind(test).is_err()
    });
    let failed: Vec<_> = failed.collect();
    assert!(failed.is_empty(), "failed for {failed:?}");
}

/// Answers the approval, or drops it, and lets the pulse go on. No cancel.
fn uncancelled(answer: Option<bool>, status: ToolStatus, told: &str) {
    run(async |protocol| {
        let mut pulse = Followed::start(protocol, None);
        let approval = pulse.approval().await;
        if let Some(answer) = answer {
            approval.send(answer).unwrap();
        } else {
            drop(approval);
        }
        let status = status.clone();
        pulse.check(PulseOutcome::Completed, 2, status, told).await;
    });
}

#[test]
fn without_a_cancel_a_yes_runs_the_call() {
    uncancelled(Some(true), ToolStatus::Complete, "Wrote");
}

#[test]
fn without_a_cancel_a_no_is_a_denial() {
    uncancelled(Some(false), ToolStatus::Error, DENIED);
}

/// Nobody can answer any more. That is a failure of the call, whatever its text says.
#[test]
fn without_a_cancel_a_dropped_approval_fails_the_call() {
    uncancelled(None, ToolStatus::Error, "Stopped");
}

/// A surface may answer the approval before or after its cancel, or drop it. None of these is a
/// denial. A "no" just before the cancel has no row, because both are true then.
fn cancel_at_the_approval(cancel_first: bool, answer: Option<bool>) {
    run(async |protocol| {
        let mut pulse = Followed::start(protocol, None);
        let approval = pulse.approval().await;
        if cancel_first {
            pulse.ctx.cancel_pulse();
        }
        match answer {
            Some(answer) => _ = approval.send(answer),
            None => drop(approval),
        }
        if !cancel_first {
            pulse.ctx.cancel_pulse();
        }
        let status = ToolStatus::Cancelled;
        pulse.check(PulseOutcome::Cancelled, 1, status, UNRUN).await;
    });
}

#[test]
fn cancel_then_no() {
    cancel_at_the_approval(true, Some(false));
}

#[test]
fn cancel_then_yes() {
    cancel_at_the_approval(true, Some(true));
}

#[test]
fn approval_dropped_then_cancel() {
    cancel_at_the_approval(false, None);
}

#[test]
fn yes_then_cancel_before_the_call_goes_on() {
    cancel_at_the_approval(false, Some(true));
}

#[test]
fn cancel_before_the_tool_gets_its_thread() {
    run(async |protocol| {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let busy = spawn_blocking(move || released.recv());
        let mut pulse = Followed::start(protocol, None);
        pulse.approval().await.send(true).unwrap();
        let runs = |signal: &RuntimeSignal| match signal {
            RuntimeSignal::TranscriptBlockStart { block, .. } => matches!(
                block,
                StreamBlock::ToolCall {
                    status: ToolStatus::Executing,
                    ..
                }
            ),
            _ => false,
        };
        while !matches!(pulse.next().await, UiUpdate::Signal(signal) if runs(&signal)) {}
        pulse.ctx.cancel_pulse();
        pulse.settle().await;
        drop(release);
        busy.await.unwrap().unwrap_err();
        // Its status was `Executing`, so section 7.5 does not promise "before execution".
        let status = ToolStatus::Cancelled;
        pulse
            .check(PulseOutcome::Cancelled, 1, status, "Cancelled")
            .await;
    });
}

#[test]
fn cancel_after_the_file_is_written_and_before_the_tool_returns() {
    run(async |protocol| {
        let index = hold_codebase_index_for_tests();
        let mut pulse = Followed::start(protocol, None);
        pulse.approval().await.send(true).unwrap();
        let written = async {
            while pulse.file().as_deref() != Some("first write") {
                yield_now().await;
            }
        };
        let limit = Duration::from_secs(10);
        tokio::time::timeout(limit, written)
            .await
            .expect("the file is not written");
        pulse.ctx.cancel_pulse();
        pulse.settle().await;
        assert!(pulse.ends().is_empty(), "the pulse ended before its tool");
        drop(index);
        let status = ToolStatus::Complete;
        pulse
            .check(PulseOutcome::Cancelled, 1, status, "Wrote")
            .await;
    });
}

/// The next request to the model shows that the result is recorded. The cancel comes with it,
/// before the supervisor can pass the result on.
fn cancel_after_the_answer(answer: bool, status: ToolStatus, told: &str) {
    run(async |protocol| {
        let mut pulse = Followed::start(protocol, Some(By::SecondRequest));
        pulse.approval().await.send(answer).unwrap();
        let status = status.clone();
        pulse.check(PulseOutcome::Cancelled, 2, status, told).await;
    });
}

#[test]
fn cancel_after_the_result_is_recorded_and_before_it_is_passed_on() {
    cancel_after_the_answer(true, ToolStatus::Complete, "Wrote");
}

#[test]
fn cancel_after_the_denial_is_recorded_and_before_it_is_passed_on() {
    cancel_after_the_answer(false, ToolStatus::Error, DENIED);
}

/// The worker ends in the same step as the cancel comes. That is too late to change anything.
#[test]
fn cancel_after_the_whole_answer_changes_nothing() {
    run(async |protocol| {
        let mut pulse = Followed::start(protocol, Some(By::EndOfAnswer));
        pulse.approval().await.send(true).unwrap();
        pulse.end().await;
        assert_eq!(pulse.ends(), ["completed"]);
        let status = ToolStatus::Complete;
        pulse
            .check(PulseOutcome::Completed, 2, status, "Wrote")
            .await;
    });
}

/// No reader of the updates may have to guess how a pulse ended.
#[test]
fn the_end_names_the_recorded_outcome() {
    run(async |protocol| {
        let mut pulse = Followed::start(protocol, Some(By::SecondRequest));
        pulse.approval().await.send(true).unwrap();
        pulse.end().await;
        assert_eq!(outcomes(&pulse.ctx).await, [PulseOutcome::Cancelled]);
        assert_eq!(pulse.ends(), ["cancelled"]);
    });
}
