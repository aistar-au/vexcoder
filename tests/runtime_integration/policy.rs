//! The surfaces share one start. What a run may do without a person is still decided for each.

use super::{Protocol, Runs, Script, calls, script, write};

/// Headless calls no HTTP hook (REF-03 P06). Nobody watches it, so a new start must not make it
/// send anything to an outside address.
#[tokio::test(flavor = "multi_thread")]
async fn headless_calls_no_http_hook() {
    let hooked = Script {
        http_hooks: true,
        ..script(vec![calls(vec![write("p1")])])
    };
    for protocol in Protocol::BOTH {
        let runs = Runs::of(protocol, &hooked).await;
        for (run, name) in [(&runs.tui.run, "TUI"), (&runs.api, "local API")] {
            let triggers: Vec<_> = run.hooks.iter().map(|hook| &hook["trigger"]).collect();
            assert_eq!(triggers, ["pre_tool", "post_tool"], "{name}");
        }
        let headless = runs.headless.unwrap().run;
        assert!(headless.file.is_some(), "headless did not write");
        assert!(headless.hooks.is_empty(), "{:?}", headless.hooks);
    }
}
