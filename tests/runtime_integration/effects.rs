//! What a call says and what it did are the same.

use super::api::{Api, local_api};
use super::envelopes::document;
use super::provider::{Protocol, Step};
use super::surfaces::{LIMIT, Run, TASK, Workspace};
use super::{calls, end, kinds, script, write};
use serde_json::json;

/// The second call finds the file of the first. "Completed" has to mean that the new text is in the file.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_replaces_a_file_that_exists() {
    let whole = |text| json!({"path": "out.txt", "content": text}).to_string();
    let second = calls(vec![("p2", "write_file", whole("two\n"))]);
    let steps = vec![calls(vec![write("p1")]), second];
    for protocol in Protocol::BOTH {
        let run = local_api(protocol, &script(steps.clone())).await;
        assert_eq!(run.file.as_deref(), Some("two\n"), "{protocol:?}");
        let told = run.requests[2]["messages"].to_string();
        assert!(!told.contains("Pending"), "{told}");
    }
}

fn look(round: usize) -> Step {
    let input = json!({"path": "in.txt", "limit": round + 1}).to_string();
    calls(vec![("p", "read_file", input)])
}

/// `rounds` different reads, then a call that comes too late.
async fn beyond(protocol: Protocol, rounds: usize, setting: Option<&str>) {
    let mut steps: Vec<Step> = (0..rounds).map(look).collect();
    steps.push(calls(vec![write("late")]));
    let space = Workspace::new(protocol, &script(steps)).await;
    let mut program = space.program();
    program.envs(setting.map(|rounds| ("VEX_MAX_TOOL_ROUNDS", rounds)));
    let api = Api::start(program).await;
    let envelopes = api.pulse(TASK, LIMIT, async |_: &_| {}).await;
    let mut run = space.finish(envelopes);
    assert_eq!(run.requests.len(), rounds + 1, "{protocol:?}");
    assert_eq!(run.file, None, "{protocol:?}: the call ran");
    let told = json!(document(&run.envelopes)).to_string();
    let reason = format!("write_file did not run: the limit of {rounds} tool rounds is reached");
    assert!(told.contains(&reason), "{told}");
    the_limit_is_the_end(&mut run);
}

/// The model gets no request after the last one, so a call in it must not run.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_after_the_round_limit_does_not_run() {
    for protocol in Protocol::BOTH {
        beyond(protocol, 24, None).await;
        beyond(protocol, 3, Some("3")).await;
    }
}

/// Recorded runs needed a 13th round to test their last change, and a local model got only 12.
#[tokio::test(flavor = "multi_thread")]
async fn a_local_model_gets_24_rounds() {
    for protocol in Protocol::BOTH {
        let mut steps: Vec<Step> = (0..23).map(look).collect();
        steps.push(calls(vec![write("p24")]));
        steps.push(Step::Text("done"));
        let run = local_api(protocol, &script(steps)).await;
        assert_eq!(run.requests.len(), 25, "{protocol:?}");
        assert_eq!(run.file.as_deref(), Some("one\n"), "{protocol:?}");
    }
}

/// The last request allows no call. Its refusal does not make a second mistake of a first one.
#[tokio::test(flavor = "multi_thread")]
async fn a_mistake_before_the_round_limit_does_not_hide_the_limit() {
    for protocol in Protocol::BOTH {
        let mut steps: Vec<Step> = (0..23).map(look).collect();
        steps.push(calls(vec![("p24", "write_file", "{}".to_string())]));
        steps.push(calls(vec![write("p25")]));
        let mut run = local_api(protocol, &script(steps)).await;
        assert_eq!((run.requests.len(), &run.file), (25, &None), "{protocol:?}");
        the_limit_is_the_end(&mut run);
    }
}

/// The limit and then one end, which is no success.
fn the_limit_is_the_end(run: &mut Run) {
    let mut kinds = kinds(&run.envelopes);
    kinds.retain(|kind| ["max_turns_reached", "error", "pulse_end"].contains(&kind.as_str()));
    assert_eq!(kinds, ["max_turns_reached", "pulse_end"]);
    assert_eq!(*end(&mut run.envelopes), "failed");
}
