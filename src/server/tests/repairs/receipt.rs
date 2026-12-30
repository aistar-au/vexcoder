//! Match admission, transport, and v1 events independently. A provider may
//! retry with no new call, or issue several calls in a single response.
use super::*;
use anyhow::{Result, ensure};
use std::collections::HashSet;

const CLEARED: &str = "[This result was removed to make room.]";

// Read the original provider IDs directly from the archived frames. Public
// runtime IDs have a different namespace and are checked against v1 results.
fn calls(response: &str) -> Vec<Value> {
    response
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| serde_json::from_str::<Value>(data).unwrap())
        .filter(|v| v["type"] == "content_block_start" && v["content_block"]["type"] == "tool_use")
        .map(|mut v| v["content_block"].take())
        .collect()
}

fn pairs(messages: &[Value]) -> Result<Vec<(&Value, &Value)>> {
    let mut pending = std::collections::VecDeque::new();
    let mut pairs = Vec::new();
    for message in messages {
        match message["role"].as_str() {
            Some("assistant") => ensure!(pending.is_empty(), "missing results"),
            Some("user") => (),
            _ => anyhow::bail!("invalid role"),
        }
        for block in message["content"].as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("tool_use") => {
                    ensure!(message["role"] == "assistant" && block["id"].is_string());
                    pending.push_back(block);
                }
                Some("tool_result") => {
                    let call = pending
                        .pop_front()
                        .ok_or_else(|| anyhow::anyhow!("unpaired result"))?;
                    ensure!(message["role"] == "user" && block["tool_use_id"] == call["id"]);
                    pairs.push((call, block));
                }
                Some("text") => (),
                _ => anyhow::bail!("unknown content block"),
            }
        }
    }
    ensure!(pending.is_empty(), "unanswered call");
    Ok(pairs)
}

impl Drop for Run {
    fn drop(&mut self) {
        if std::thread::panicking() {
            for a in &self.admissions {
                let calls = pairs(&a.after).map(|p| p.len());
                eprintln!("request {}: {calls:?} pairs, cut {:?}", a.ordinal, a.cut);
            }
        }
    }
}

fn history(run: &Run, responses: &[String]) -> Result<()> {
    let observations = &run.admissions;
    ensure!(!observations.is_empty() && observations.len() == run.requests.len());
    ensure!(run.request_ids.len() == run.requests.len());
    let mut ids = HashSet::new();
    let question = &run.requests[0]["messages"][0]["content"];
    let mut previous = &[][..];
    for (n, (obs, wire)) in observations.iter().zip(&run.requests).enumerate() {
        let attempt = n + 1;
        ensure!(!obs.task.is_empty() && obs.task == observations[0].task && obs.pulse == 1);
        ensure!(
            obs.ordinal == attempt && obs.request_id == run.request_ids[n],
            "displaced admission at {attempt}"
        );
        ensure!(!obs.request_id.is_empty() && ids.insert(&obs.request_id));
        ensure!(wire["model"] == "local/default" && wire["stream"] == true);
        ensure!(
            wire["messages"].as_array() == Some(&obs.after),
            "wire mismatch at {attempt}"
        );
        ensure!(
            obs.before.starts_with(previous),
            "undeclared rewrite before request {attempt}"
        );
        let text = obs.after[0]["content"].as_str().unwrap();
        ensure!(
            text.split("\n\n[removed from this conversation to make room]")
                .next()
                == question.as_str()
        );
        let incoming = if n == 0 {
            Vec::new()
        } else {
            calls(&responses[n - 1])
        };
        let old = pairs(previous)?;
        let before = pairs(&obs.before)?;
        let after = pairs(&obs.after)?;
        ensure!(
            before.len() == old.len() + incoming.len(),
            "missing input at {attempt}"
        );
        ensure!(
            after.len() >= incoming.len(),
            "missing newest exchange at {attempt}"
        );
        let (kept, newest) = after.split_at(after.len() - incoming.len());
        for ((raw, original), sent) in incoming.iter().zip(&before[old.len()..]).zip(newest) {
            ensure!(
                raw["id"] == sent.0["id"] && raw["name"] == sent.0["name"] && original.0 == sent.0
            );
            ensure!(sent.1["content"] != CLEARED && sent.1["is_error"] == original.1["is_error"]);
        }
        let mut changed = kept.len() != old.len();
        let mut prior = old.into_iter();
        for &(call, result) in kept {
            let (_, source) = prior
                .find(|(candidate, _)| *candidate == call)
                .ok_or_else(|| anyhow::anyhow!("changed or reordered call at {attempt}"))?;
            if result != source {
                ensure!(
                    source["is_error"] != true
                        && crate::api::client::is_readonly_tool(call["name"].as_str().unwrap())
                );
                let mut cleared = source.clone();
                cleared["content"] = json!(CLEARED);
                ensure!(result == &cleared, "changed result at {attempt}");
                changed = true;
            }
        }
        let counts = (obs.before.len(), obs.after.len());
        ensure!(
            obs.cut == changed.then_some(counts),
            "undeclared or spurious cut at {attempt}"
        );
        if !changed && !previous.is_empty() {
            ensure!(
                obs.after.starts_with(previous),
                "undeclared rewrite at {attempt}"
            );
        }
        previous = &obs.after;
    }
    Ok(())
}

pub(super) fn validate(run: &Run, responses: &[String], outcome: &str, expected: &[ToolStatus]) {
    let events = &run.envelopes;
    let mut started = Vec::new();
    let mut statuses = Vec::new();
    let mut errors = 0;
    let mut cancelled = None;
    let mut names = responses.iter().flat_map(|s| calls(s));
    for (i, e) in events.iter().enumerate() {
        assert_eq!(
            (e.task_id.as_str(), e.pulse, e.seq),
            (TASK_ID, 1, i as u64 + 1)
        );
        assert_eq!(matches!(e.signal, RuntimeSignal::PulseStart { .. }), i == 0);
        assert_eq!(
            matches!(e.signal, RuntimeSignal::PulseEnd { .. }),
            i + 1 == events.len()
        );
        match &e.signal {
            RuntimeSignal::PulseEnd { status, .. } => assert_eq!(status, outcome),
            RuntimeSignal::ToolCallStarted {
                tool_call_id,
                tool_name,
                ..
            } => {
                assert_eq!(names.next().unwrap()["name"], *tool_name);
                assert!(!started.contains(&tool_call_id));
                started.push(tool_call_id);
            }
            RuntimeSignal::ToolCallCompleted { tool_call_id, .. } => {
                statuses.push((tool_call_id, Complete))
            }
            RuntimeSignal::ToolCallFailed {
                tool_call_id,
                output,
                ..
            } => {
                // A cancelled approval grants no tool effect. P03 still closes
                // the open public call with a correlated synthetic failure.
                let synthetic = output == "Call ended without a result";
                let status = if synthetic { Cancelled } else { Error };
                if synthetic || cancelled.is_some() {
                    assert_eq!(cancelled.take(), Some(tool_call_id));
                }
                statuses.push((tool_call_id, status));
            }
            RuntimeSignal::ToolCallStatusUpdated {
                tool_call_id,
                status: Cancelled,
            } => {
                assert!(cancelled.replace(tool_call_id).is_none());
            }
            RuntimeSignal::Error {
                code,
                message,
                recoverable,
                ..
            } => {
                errors += 1;
                assert_eq!(code, "runtime_error");
                if expected.is_empty() {
                    assert_eq!(message, "sse_parse_error: provider reported an error");
                    assert!(!recoverable);
                } else {
                    assert!(
                        message.starts_with("Wrong tool arguments twice"),
                        "{message}"
                    );
                }
            }
            _ => {}
        }
    }
    assert!(!events.is_empty());
    assert!(cancelled.is_none());
    assert!(names.next().is_none());
    assert_eq!(errors, usize::from(outcome == "failed"));
    assert_eq!(started.len(), expected.len());
    assert_eq!(
        statuses,
        started
            .into_iter()
            .zip(expected.iter().cloned())
            .collect::<Vec<_>>()
    );
    history(run, responses).unwrap();
}

// The third request has already seen three calls (including a pair). The
// fourth is its retry. Only that retry is allowed to clear the first result.
#[tokio::test]
async fn match_private_cut_on_retry_after_parallel_calls() {
    let f = fixtures().await;
    let mut frames = vec![json!({"type":"message_start","message":{
        "id":"pair","type":"message","role":"assistant","model":"local/default","content":[]}})];
    for (index, id) in ["left", "right"].iter().enumerate() {
        frames.push(
            json!({"type":"content_block_start","index":index,"content_block":{
            "type":"tool_use","id":id,"name":"read_file","input":{"path":PAGES,"limit":2}}}),
        );
        frames.push(json!({"type":"content_block_stop","index":index}));
    }
    frames.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}));
    frames.push(json!({"type":"message_stop"}));
    let responses = vec![
        f.carriage.responses[0].clone(),
        frames.iter().map(|v| format!("data: {v}\n\n")).collect(),
        REFUSAL.to_owned(),
        f.carriage.responses[4].clone(),
    ];
    let mut run = replay(
        Trial {
            task: "read".to_owned(),
            responses: responses.clone(),
        },
        &[
            (SCAN, &f.scan_source, &f.scan_source),
            (PAGES, &f.pages_source, &f.pages_source),
        ],
        &f.support,
        &[],
        "completed",
        &[Complete, Complete, Complete],
    )
    .await;
    assert_eq!(
        run.admissions.iter().map(|a| a.cut).collect::<Vec<_>>(),
        [None, None, None, Some((5, 5))]
    );
    let sent = &run.admissions[3].after;
    assert_eq!(sent[2]["content"][0]["content"], CLEARED);
    assert_eq!(sent[3..], run.admissions[2].after[3..]);

    run.admissions.swap(2, 3);
    assert!(
        history(&run, &responses)
            .unwrap_err()
            .to_string()
            .contains("displaced admission")
    );
    run.admissions.swap(2, 3);
    // Remove a complete exchange from both records, without declaring a cut.
    run.admissions[2].after.drain(1..3);
    run.requests[2]["messages"] = json!(run.admissions[2].after);
    assert!(
        history(&run, &responses)
            .unwrap_err()
            .to_string()
            .contains("undeclared or spurious cut")
    );
}
