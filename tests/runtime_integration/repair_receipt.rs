use super::*;
use vexcoder::runtime::RuntimeSignal;

pub(super) fn check_pulse(run: &Run, outcome: &str, calls: usize) {
    let events = &run.envelopes;
    let ids = envelopes::check(&events.iter().map(|e| json!(e)).collect::<Vec<_>>()).unwrap();
    assert_eq!(ids.len(), calls);
    assert!(
        matches!(&events.last().unwrap().signal, RuntimeSignal::PulseEnd{status,..} if status == outcome)
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e.signal, RuntimeSignal::PulseEnd { .. }))
            .count(),
        1
    );
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event.seq, index as u64 + 1);
        assert_eq!(event.pulse, events[0].pulse);
        assert_eq!(
            matches!(event.signal, RuntimeSignal::PulseStart { .. }),
            index == 0
        );
    }
}

// A single call per response in these trials. A cancellation while awaiting approval
// has its own status and no tool result. A denial still requires a failed result.
pub(super) fn validate(run: &Run, outcome: &str, expected: &[ToolStatus]) {
    check_pulse(run, outcome, expected.len());
    let events = &run.envelopes;
    let mut cuts = std::collections::HashSet::new();
    let mut errors = 0;
    let mut results = Vec::new();
    let mut calls = Vec::new();
    for e in events {
        match &e.signal {
            RuntimeSignal::ToolCallStarted { tool_call_id, .. } => calls.push(tool_call_id),
            RuntimeSignal::ToolCallCompleted { tool_call_id, .. } => {
                results.push((tool_call_id, Complete))
            }
            RuntimeSignal::ToolCallFailed { tool_call_id, .. } => {
                results.push((tool_call_id, Error))
            }
            RuntimeSignal::HistoryRemoved { .. } => {
                cuts.insert(calls.len());
            }
            RuntimeSignal::Error { code, message, .. } => {
                errors += 1;
                assert_eq!(code, "runtime_error");
                assert!(
                    message.starts_with("Wrong tool arguments twice"),
                    "{message}"
                );
            }
            _ => {}
        }
    }
    assert_eq!(errors, usize::from(outcome == "failed"));
    assert_eq!(calls.len(), expected.len());
    let wanted: Vec<_> = calls
        .iter()
        .copied()
        .zip(expected.iter().cloned())
        .filter(|(_, s)| *s != Cancelled)
        .collect();
    assert_eq!(results, wanted);
    if expected.last() == Some(&Cancelled) {
        assert_eq!(outcome, "cancelled");
        assert_eq!(ends(run).last(), Some(&Cancelled));
    }
    // Every retained exchange is ordered, paired, and unchanged except for a declared clear.
    let mut previous = Vec::new();
    let mut seen = std::collections::HashMap::new();
    for (n, request) in run.requests.iter().enumerate() {
        let wire = egress::said(request);
        let turns = wire["turns"].as_array().unwrap();
        let question = run.requests[0]["messages"][0]["content"].as_str().unwrap();
        let text = turns[0][2].as_str().unwrap();
        assert_eq!(
            text.split("\n\n[removed from this conversation to make room]")
                .next(),
            Some(question)
        );
        assert_eq!(request["model"], "local/default");
        assert_eq!(request["stream"], true);
        let mut current = Vec::new();
        let mut at = 0;
        let mut latest = None;
        for (i, t) in turns.iter().enumerate() {
            if t[1] == "text" {
                continue;
            }
            let id = t[2].as_str().unwrap();
            if t[1] == "call" {
                assert_eq!(t[0], "assistant");
                assert_eq!(turns[i + 1][1], "result");
                assert_eq!(turns[i + 1][2], id);
                at += calls[at..n].iter().position(|c| c.as_str() == id).unwrap() + 1;
                current.push(at);
                latest = Some(at);
            } else {
                assert_eq!(t[0], "user");
                assert_eq!(turns[i - 1][1], "call");
            }
            let key = (id.to_owned(), t[1].clone());
            if let Some(old) = seen.insert(key, t.clone())
                && old != *t
            {
                assert!(cuts.contains(&n), "undeclared change at request {n}");
                assert_eq!(t[1], "result");
                assert_eq!(t[3], "[This result was removed to make room.]");
            }
        }
        if n > 0 {
            assert_eq!(latest, Some(n));
            if !cuts.contains(&n) {
                assert_eq!(
                    previous,
                    current[..current.len() - 1],
                    "missing history at request {n}"
                );
            }
        }
        previous = current;
    }
}
