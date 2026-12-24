//! What a call says and what it did are the same.

use super::api::local_api;
use super::envelopes::document;
use super::provider::{Protocol, Step};
use super::surfaces::Run;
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

/// The model gets no request after the last one, so a call in it must not run.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_after_the_round_limit_does_not_run() {
    let look = |round: usize| {
        let input = json!({"path": "in.txt", "limit": round + 1}).to_string();
        calls(vec![("p", "read_file", input)])
    };
    for protocol in Protocol::BOTH {
        let mut steps: Vec<Step> = (0..12).map(look).collect();
        steps.push(calls(vec![write("p13")]));
        let mut run = local_api(protocol, &script(steps)).await;
        assert_eq!(run.requests.len(), 13, "{protocol:?}");
        assert_eq!(run.file, None, "{protocol:?}: the call ran");
        let last = document(&run.envelopes);
        let told = json!(last).to_string();
        assert!(
            told.contains("write_file did not run: the limit of 12"),
            "{told}"
        );
        the_limit_is_the_end(&mut run);
    }
}

/// The last request allows no call. Its refusal does not make a second mistake of a first one.
#[tokio::test(flavor = "multi_thread")]
async fn a_mistake_before_the_round_limit_does_not_hide_the_limit() {
    let look = |round: usize| {
        let input = json!({"path": "in.txt", "limit": round + 1}).to_string();
        calls(vec![("p", "read_file", input)])
    };
    for protocol in Protocol::BOTH {
        let mut steps: Vec<Step> = (0..11).map(look).collect();
        steps.push(calls(vec![("p12", "write_file", "{}".to_string())]));
        steps.push(calls(vec![write("p13")]));
        let mut run = local_api(protocol, &script(steps)).await;
        assert_eq!((run.requests.len(), &run.file), (13, &None), "{protocol:?}");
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
