//! Old history that left the prompt. Every surface learns it from one event, and only when some left.

use super::egress::said;
use super::*;
use serde_json::Value;

const EVENT: &str = "history_removed";

pub const ROUNDS: usize = 14;

/// Rounds that do not fit into 8,192 tokens together, so history is removed more than once.
pub fn long() -> Script {
    let step = |round: usize| {
        let content = format!("round {round}, one two three four five six seven\n").repeat(60);
        let input = json!({"path": "out.txt", "content": content});
        let id: &'static str = format!("p{round}").leak();
        calls(vec![(id, "write_file", input.to_string())])
    };
    Script {
        window: Some(8_192),
        ..script((0..ROUNDS).map(step).collect())
    }
}

/// The messages of each request, without the system text.
fn turns(run: &Run) -> Vec<usize> {
    let count = |request| said(request)["turns"].as_array().unwrap().len();
    run.requests.iter().map(count).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_surface_gets_the_event_for_each_removal() {
    let mut seen: Vec<Vec<Value>> = Vec::new();
    row(long(), |runs| {
        // A round adds two messages, so a request that is not longer has lost some.
        let turns = turns(&runs.tui.run);
        let shorter: Vec<usize> = (1..turns.len())
            .filter(|at| turns[*at] <= turns[at - 1])
            .collect();
        assert!(shorter.len() > 1, "{turns:?}");

        let mut of_surfaces = Vec::new();
        for run in [&runs.tui.run, &runs.api] {
            let kinds = kinds(&run.envelopes);
            // Nobody ends a pulse twice, so this is the number of answers that began before it.
            let answers = |at: usize| {
                kinds[..at]
                    .iter()
                    .filter(|kind| *kind == "tool_call_started")
            };
            let places = (0..kinds.len()).filter(|at| kinds[*at] == EVENT);
            let places: Vec<usize> = places.map(|at| answers(at).count()).collect();
            assert_eq!(
                places, shorter,
                "after the earlier answers, before the next one"
            );
            assert_eq!(kinds[0], "pulse_start");

            let signals = run.envelopes.iter().map(|envelope| json!(envelope.signal));
            of_surfaces.push(
                signals
                    .filter(|signal| signal["type"] == EVENT)
                    .collect::<Vec<_>>(),
            );
        }
        let records = &runs.headless.as_ref().unwrap().records;
        let records = records.iter().filter(|record| record["type"] == EVENT);
        of_surfaces.push(records.cloned().collect());
        assert_eq!(of_surfaces[0], of_surfaces[1], "TUI and local API");
        assert_eq!(of_surfaces[0], of_surfaces[2], "TUI and headless");

        for (event, at) in of_surfaces[0].iter().zip(&shorter) {
            assert_eq!(event["reason"], "window");
            assert_eq!(event["messages_after"], turns[*at], "what the request has");
            assert_eq!(
                event["messages_before"],
                turns[at - 1] + 2,
                "and would have had"
            );
            assert_eq!(
                event.as_object().unwrap().len(),
                4,
                "no other field: {event}"
            );
        }
        // The screen says it in its own words, from the saved record of the same event.
        let saved = &runs.tui.saved.context_compaction;
        assert_eq!(saved.len(), shorter.len());
        assert!(saved.iter().all(|record| record.summary.is_empty()));
        seen.push(of_surfaces.swap_remove(0));
    })
    .await;
    assert_eq!(seen[0], seen[1], "the two protocols");
}

#[tokio::test(flavor = "multi_thread")]
async fn no_event_when_nothing_was_removed() {
    let short = script(vec![calls(vec![read("p1")]), calls(vec![write("p2")])]);
    row(short, |runs| {
        for run in [&runs.tui.run, &runs.api] {
            assert!(!kinds(&run.envelopes).iter().any(|kind| kind == EVENT));
        }
        assert!(runs.tui.saved.context_compaction.is_empty());
        let records = &runs.headless.as_ref().unwrap().records;
        assert_eq!(records.len(), 2, "one pulse and its summary: {records:?}");
    })
    .await;
}
