//! What a call says and what it did are the same.

use super::api::local_api;
use super::envelopes::document;
use super::provider::{Protocol, Step};
use super::{calls, script, write};
use serde_json::json;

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
        let run = local_api(protocol, &script(steps)).await;
        assert_eq!(run.requests.len(), 13, "{protocol:?}");
        assert_eq!(run.file, None, "{protocol:?}: the call ran");
        let last = document(&run.envelopes);
        let told = json!(last).to_string();
        assert!(
            told.contains("write_file did not run: the limit of 12"),
            "{told}"
        );
    }
}
