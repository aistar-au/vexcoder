//! Results that the provider supplies itself, for a call that it ran.

use super::api::local_api;
use super::compare::Runs;
use super::envelopes::{check, document, named};
use super::provider::{Protocol, Step, event, message_end};
use super::surfaces::Run;
use super::tui::tui;
use super::{ends, script};
use serde_json::json;
use vexcoder::runtime::PulseEntry;
use vexcoder::state::ToolStatus::Complete;

/// An answer with a call that the provider ran and its result, without its start.
pub fn ran(prompt: usize, call: &str, result_for: &str) -> String {
    let (tool, start) = ("tool_use", "content_block_start");
    let input = json!({"path": "in.txt"});
    let blocks = [
        json!({"type": tool, "id": call, "name": "read_file", "input": input}),
        json!({"type": "tool_result", "tool_use_id": result_for, "content": "alpha", "is_error": false}),
        json!({"type": "text", "text": "finished"}),
    ];
    let block = |(index, block)| {
        event(json!({"type": start, "index": index, "content_block": block}))
            + &event(json!({"type": "content_block_stop", "index": index}))
    };
    let blocks: String = blocks.into_iter().enumerate().map(block).collect();
    blocks + &message_end(prompt, "end_turn")
}

/// The call and the results in the document of a run: names, tools and texts.
fn call_and_results(run: &Run) -> (String, Vec<(String, Option<String>, String)>) {
    let entries = &document(&run.envelopes).completed_turns[0].entries;
    let mut calls = entries.iter().filter_map(|entry| match entry {
        PulseEntry::ToolCall { id, .. } => Some(id.clone()),
        _ => None,
    });
    let results = entries.iter().filter_map(|entry| match entry {
        PulseEntry::ToolResult {
            tool_call_id,
            tool_name,
            output,
            ..
        } => Some((tool_call_id.clone(), tool_name.clone(), output.clone())),
        _ => None,
    });
    let call = calls.next().unwrap();
    assert_eq!(calls.next(), None);
    (call, results.collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn result_of_the_call() {
    let script = script(vec![Step::Ran("p1", "p1")]);
    let mut runs = Runs::of(Protocol::MessagesV1, &script).await;
    for run in [&runs.tui.run, &runs.api] {
        let (call, results) = call_and_results(run);
        let tool = Some("read_file".to_string());
        assert_eq!(results, [(call, tool, "alpha".to_string())]);
        assert_eq!(ends(run), [Complete]);
        assert_eq!(run.requests.len(), 1, "the runtime does not run it again");
    }
    runs.agree();
}

/// The result is for a call that was not made. It gets a name of its own on every surface, and
/// the call that was made does not take it: the runtime runs that call.
#[tokio::test(flavor = "multi_thread")]
async fn result_with_a_wrong_name() {
    let script = script(vec![Step::Ran("p1", "p9")]);
    let protocol = Protocol::MessagesV1;
    let (tui, api) = tokio::join!(tui(protocol, &script), local_api(protocol, &script));
    for run in [&tui.run, &api] {
        let (call, results) = call_and_results(run);
        let [wrong, own] = &results[..] else {
            panic!("not two results: {results:?}");
        };
        assert_ne!(wrong.0, call);
        assert_eq!((wrong.1.as_deref(), wrong.2.as_str()), (None, "alpha"));
        assert_eq!((&own.0, own.1.as_deref()), (&call, Some("read_file")));
        assert_eq!(ends(run), [Complete]);
        let sent: Vec<_> = run.envelopes.iter().map(|e| json!(e)).collect();
        let error = check(&sent).unwrap_err();
        assert!(error.starts_with("no call has this name"), "{error}");
    }
    assert_eq!(named(&tui.run.envelopes), named(&api.envelopes));
    assert_eq!(named(&tui.run.requests), named(&api.requests));
}
