//! What the conversation does to its document, each surface gets as the same signals.
use super::super::streaming::OWN_TEXT_INDEX;
use super::broken_arguments::chat_call;
use super::cut_answers::{call, ended};
use super::*;
use crate::runtime::json_handoff::RuntimeSignal;
use crate::runtime::task_document::{PulseOutcome, TaskDocumentCondenser};
use crate::usage::PulseTokens;

/// Runs the pulse, and builds a document from the sent signals only.
async fn the_same_document(answers: Vec<Vec<String>>) -> Result<Vec<RuntimeSignal>> {
    let dir = tempfile::tempdir()?;
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(answers)));
    let mut manager = ConversationManager::new(client, ToolOperator::new(dir.path().to_path_buf()));
    let (sender, mut updates) = tokio::sync::mpsc::unbounded_channel();
    let pulse = async {
        let outcome = manager
            .send_message("Write a.txt".into(), Some(&sender))
            .await;
        drop(sender);
        outcome
    };
    let surface = async {
        let mut signals = Vec::new();
        while let Some(update) = updates.recv().await {
            match update {
                ConversationStreamUpdate::Signal(signal) => signals.push(*signal),
                ConversationStreamUpdate::ToolApprovalRequest(request) => {
                    request.response_tx.send(true).unwrap();
                }
                _ => {}
            }
        }
        signals
    };
    let (_, signals) = tokio::join!(pulse, surface);

    let own = manager.task_doc().unwrap();
    let condenser = TaskDocumentCondenser::new();
    let mut shown = condenser.begin_task(own.info.clone());
    shown.info.next_step_id = 0;
    let policy = crate::state::PulseToolPolicy::default();
    condenser.begin_turn(&mut shown, "Write a.txt".into(), 0, policy);
    for signal in signals.clone() {
        // Only shown: a text of the runtime itself is not in the document of the conversation.
        if let RuntimeSignal::TranscriptBlockStart { index, .. }
        | RuntimeSignal::TranscriptBlockDelta { index, .. } = signal
            && index >= OWN_TEXT_INDEX
        {
            continue;
        }
        condenser.apply_runtime_signal(&mut shown, signal);
    }
    condenser.finish_turn(
        &mut shown,
        PulseOutcome::Completed,
        PulseTokens::default(),
        0,
    );
    let (own, shown) = (&own.completed_turns[0], &shown.completed_turns[0]);
    assert_eq!(
        serde_json::to_value(&shown.entries)?,
        serde_json::to_value(&own.entries)?
    );
    Ok(signals)
}

fn said(text: &str) -> Vec<String> {
    let start = json!({ "type": "content_block_start", "index": 0,
        "content_block": { "type": "text", "text": "" } });
    let delta = json!({ "type": "content_block_delta", "index": 0,
        "delta": { "type": "text_delta", "text": text } });
    let stop = json!({ "type": "content_block_stop", "index": 0 });
    let frames = [start, delta, stop].map(|frame| format!("data: {frame}"));
    ended(frames.to_vec(), "end_turn")
}

#[tokio::test]
async fn the_signals_of_a_pulse_make_the_same_document() -> Result<()> {
    let whole = r#"{"path":"a.txt","content":"new"}"#;
    let other = r#"{"file_path":"a.txt","text":"new"}"#;
    let wrong = r#"{"path":"a.txt"}"#;
    for input in [whole, other, wrong] {
        for answer in [
            ended(call("write_file", input), "tool_use"),
            chat_call(json!(input)),
        ] {
            let signals = the_same_document(vec![answer, said("Done")]).await?;
            let last = signals.iter().filter(|signal| {
                matches!(signal, RuntimeSignal::TranscriptBlockPhaseUpdated { .. })
            });
            assert_eq!(last.count(), 1, "the last text is the answer: {signals:#?}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_cut_answer_makes_the_same_document() -> Result<()> {
    let whole = r#"{"path":"a.txt","content":"new"}"#;
    for answer in [
        call("write_file", &whole[..20]),
        ended(call("write_file", whole), "max_tokens"),
        said("Done")[..2].to_vec(),
    ] {
        the_same_document(vec![answer]).await?;
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_the_local_api_shows_every_fragment_and_the_arguments_last() -> Result<()> {
    let fragments = ["{\"path\":", "\"a\"}", " ", ""];
    let mut answer = call("read_file", fragments[0]);
    let close = answer.pop().unwrap();
    for fragment in &fragments[1..] {
        answer.push(call("read_file", fragment).remove(2));
    }
    answer.push(close);
    let signals = the_same_document(vec![ended(answer, "tool_use"), said("Done")]).await?;

    let (mut text, mut shown) = (Vec::new(), Vec::new());
    for signal in signals {
        match signal {
            RuntimeSignal::TranscriptBlockComplete { .. } => break,
            RuntimeSignal::TranscriptBlockDelta { delta, .. } => text.push(delta),
            RuntimeSignal::ToolCallArgumentsDelta {
                delta, arguments, ..
            } => shown.push((delta, arguments)),
            _ => {}
        }
    }
    assert_eq!(text, fragments[..3]);
    let values = [None, None, Some(json!({ "path": "a" }))];
    let expected: Vec<_> = fragments
        .map(String::from)
        .into_iter()
        .zip(values)
        .collect();
    assert_eq!(shown, expected);
    Ok(())
}
