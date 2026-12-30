//! A pulse has one end, and it says what the conversation recorded.
use super::*;
use crate::runtime::task_document::PulseEntry;
use crate::state::StreamFailure;
use crate::state::ToolStatus;
use futures::StreamExt;

/// All ends that the surfaces get for the pulses of `ctx`, which is dropped to close the updates.
async fn all_ends(
    ctx: RuntimeContext,
    mut updates: crate::runtime::inbox::Receiver,
) -> Vec<Result<PulseOutcome, StreamFailure>> {
    drop(ctx);
    let mut ends = Vec::new();
    let read = async {
        while let Some(update) = updates.recv().await {
            match update {
                UiUpdate::PulseComplete => ends.push(Ok(PulseOutcome::Completed)),
                UiUpdate::PulseCancelled => ends.push(Ok(PulseOutcome::Cancelled)),
                UiUpdate::PulseLimitReached { .. } => ends.push(Ok(PulseOutcome::MaxTurnsReached)),
                UiUpdate::StreamError { code, message } => {
                    ends.push(Err(StreamFailure { code, message }))
                }
                UiUpdate::Error(message) => ends.push(Err(StreamFailure {
                    code: "runtime_error".into(),
                    message,
                })),
                UiUpdate::ToolApprovalRequest(request) => {
                    let _ = request.response_tx.send(true);
                }
                _ => {}
            }
        }
    };
    let read = tokio::time::timeout(Duration::from_secs(20), read).await;
    read.expect("the pulse did not end");
    ends
}

fn write(path: &str) -> (&'static str, Value) {
    ("write_file", json!({ "path": path, "content": "new" }))
}

#[tokio::test]
async fn plan_05_a_lost_answer_has_one_error() {
    for protocol in PROTOCOLS {
        let whole = tool_round(protocol, &[write("a.txt")]);
        let frames: Vec<_> = whole.split_inclusive("\n\n").collect();
        // Every cut before the reason for the end.
        for kept in 1..frames.len() {
            let lost = frames[..kept].concat();
            if lost.contains("message_delta") {
                continue;
            }
            let mut session = Session::new(protocol, Some(lost)).await;
            session.ctx.start_pulse("write a.txt".into());
            let conversation = Arc::clone(&session.ctx.conversation);
            let ends = all_ends(session.ctx, session.updates).await;
            let [Err(error)] = &ends[..] else {
                panic!("{protocol:?}: {ends:?}");
            };
            let open = protocol == ModelProtocol::MessagesV1 && kept < 3;
            let code = if open {
                "incomplete_tool_arguments"
            } else {
                "incomplete_response"
            };
            assert_eq!(error.code, code, "{protocol:?} {kept}: {error}");
            let conversation = conversation.lock().await;
            let pulses = &conversation.task_doc().unwrap().completed_turns;
            let message = error.to_string();
            assert_eq!(pulses[0].outcome, PulseOutcome::Failed { message });
            assert_eq!(session.requests.lock().unwrap().len(), 1);
            let files = std::fs::read_dir(session.workspace.path()).unwrap();
            assert_eq!(files.count(), 0, "{protocol:?}: the call ran");
        }
    }
}

/// Cancels the pulse from inside the worker, when it asks for the answer with this number. The
/// worker then finishes before anyone can stop it, or waits and is stopped.
struct CancelsAt {
    answer: usize,
    silent: bool,
    asked: Mutex<usize>,
    cancel: CancellationToken,
    answers: MockApiClient,
}

impl MockStreamProducer for CancelsAt {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut asked = self.asked.lock().unwrap();
        *asked += 1;
        if *asked == self.answer {
            self.cancel.cancel();
            if self.silent {
                return Ok(futures::stream::pending().boxed());
            }
        }
        self.answers.create_mock_stream(messages)
    }
}

/// The end that the surfaces get, the outcome that the conversation has, and its one call.
async fn cancelled_at_the_answer(silent: bool) -> (PulseOutcome, PulseOutcome, bool, ToolStatus) {
    let protocol = ModelProtocol::ChatCompat;
    let sent = [tool_round(protocol, &[write("a.txt")]), answer(protocol)];
    let cancel = CancellationToken::new();
    let client = CancelsAt {
        answer: 2,
        silent,
        asked: Mutex::new(0),
        cancel: cancel.clone(),
        answers: MockApiClient::new(sent.map(|text| vec![text]).to_vec()),
    };
    let space = tempfile::tempdir().unwrap();
    let manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(client)),
        ToolOperator::new(space.path().to_path_buf()),
    );
    let (tx, updates) = crate::runtime::inbox::channel();
    let mut ctx = RuntimeContext::new(manager, tx, cancel);
    ctx.start_pulse("write a.txt".into());
    let conversation = Arc::clone(&ctx.conversation);
    let mut ends = all_ends(ctx, updates).await;
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert!(space.path().join("a.txt").exists());

    let conversation = conversation.lock().await;
    let [pulse] = &conversation.task_doc().unwrap().completed_turns[..] else {
        panic!("not one pulse");
    };
    let mut call = None;
    let mut failed = None;
    for entry in &pulse.entries {
        match entry {
            PulseEntry::ToolCall { status, .. } => call = Some(status.clone()),
            PulseEntry::ToolResult { is_error, .. } => failed = Some(*is_error),
            _ => {}
        }
    }
    let end = ends.remove(0).unwrap();
    (end, pulse.outcome.clone(), failed.unwrap(), call.unwrap())
}

#[tokio::test]
async fn plan_05_the_first_of_cancel_and_answer_is_the_end() {
    for (silent, first) in [
        (true, PulseOutcome::Cancelled),
        (false, PulseOutcome::Completed),
    ] {
        for _ in 0..50 {
            let (end, recorded, failed, call) = cancelled_at_the_answer(silent).await;
            assert_eq!((&end, &recorded), (&first, &first));
            // The result was recorded before the cancel, so it stays.
            assert_eq!((failed, call), (false, ToolStatus::Complete));
        }
    }
}

#[tokio::test]
async fn plan_05_the_limit_of_the_rounds_is_the_end() {
    let protocol = ModelProtocol::ChatCompat;
    let rounds = (0..200).map(|n| vec![tool_round(protocol, &[write(&format!("{n}.txt"))])]);
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(rounds.collect())));
    let space = tempfile::tempdir().unwrap();
    let operator = ToolOperator::new(space.path().to_path_buf());
    let (tx, updates) = crate::runtime::inbox::channel();
    let manager = ConversationManager::new(client, operator);
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    ctx.start_pulse("write many files".into());
    let ends = all_ends(ctx, updates).await;
    assert!(
        matches!(ends.as_slice(), [Ok(PulseOutcome::MaxTurnsReached)]),
        "{ends:?}"
    );
}

/// The provider gives a reason that is no error of the stream. The call still does not run.
#[tokio::test]
async fn plan_05_an_incomplete_answer_runs_no_call() {
    for protocol in PROTOCOLS {
        let whole = tool_round(protocol, &[write("a.txt")]);
        let refused = whole
            .replace(
                "\"finish_reason\":\"tool_calls\"",
                "\"finish_reason\":\"content_filter\"",
            )
            .replace(
                "\"stop_reason\":\"tool_use\"",
                "\"stop_reason\":\"refusal\"",
            );
        assert_ne!(whole, refused);
        let mut session = Session::new(protocol, Some(refused)).await;
        session.ctx.start_pulse("write a.txt".into());
        let ends = all_ends(session.ctx, session.updates).await;
        let [Err(error)] = &ends[..] else {
            panic!("{protocol:?}: {ends:?}");
        };
        assert_eq!(error.code, "incomplete_response");
        assert_eq!(error.message, "The provider did not complete the answer");
        let files = std::fs::read_dir(session.workspace.path()).unwrap();
        assert_eq!(files.count(), 0, "{protocol:?}: the call ran");
    }
}

/// Nobody knows how far a stopped command came, so its call has no result and is not complete.
#[tokio::test]
async fn plan_05_a_call_that_was_stopped_is_not_completed() {
    for protocol in PROTOCOLS {
        let calls = tool_round(protocol, &[("run_command", slow_command())]);
        let mut session = Session::new(protocol, Some(calls)).await;
        session.ctx.start_pulse("wait".into());
        let pid = round::attached_pid(&mut session).await;
        session.ctx.cancel_pulse();
        let conversation = Arc::clone(&session.ctx.conversation);
        let ends = all_ends(session.ctx, session.updates).await;
        assert!(
            matches!(ends.as_slice(), [Ok(PulseOutcome::Cancelled)]),
            "{protocol:?}: {ends:?}"
        );
        round::assert_stopped(pid).await;
        let conversation = conversation.lock().await;
        let pulse = &conversation.task_doc().unwrap().completed_turns[0];
        assert_eq!(pulse.outcome, PulseOutcome::Cancelled);
        let mut calls = 0;
        for entry in &pulse.entries {
            match entry {
                PulseEntry::ToolCall { status, .. } => {
                    calls += 1;
                    assert_ne!(*status, ToolStatus::Complete, "{protocol:?}");
                }
                PulseEntry::ToolResult { output, .. } => panic!("{protocol:?}: {output}"),
                _ => {}
            }
        }
        assert_eq!(calls, 1);
        assert_eq!(session.requests.lock().unwrap().len(), 1, "not run again");
    }
}
