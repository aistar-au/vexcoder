//! Every surface asks the model server for its window and its protocol before the first request,
//! and then has the same budget.

use super::*;

const BIG: usize = 32_768;

fn asks(window: Option<usize>, setting: Option<usize>, steps: Vec<Step>) -> Script {
    Script {
        window,
        setting,
        ..script(steps)
    }
}

/// About 6,900 tokens in one call. With the tools and the reserve it needs more than the 8,192
/// that are assumed for a local server that names no window.
fn large_call() -> Vec<Step> {
    let line = "one two three four five six seven eight nine ten eleven twelve\n";
    let arguments = json!({"path": "out.txt", "content": line.repeat(480)});
    vec![calls(vec![("p1", "write_file", arguments.to_string())])]
}

async fn completes(script: Script) {
    row(script, |runs| {
        for run in [&runs.tui.run, &runs.api] {
            assert_eq!((run.requests.len(), ends(run)), (2, vec![Complete]));
            assert!(run.file.is_some());
        }
    })
    .await;
}

/// The pulse fails before anything is sent, and in the same way on every surface.
async fn is_too_small(script: Script) {
    for protocol in Protocol::BOTH {
        let mut runs = Runs::of(protocol, &script).await;
        for run in [&mut runs.tui.run, &mut runs.api] {
            assert_eq!(run.requests.len(), 0);
            let error = document(&run.envelopes).last_error.unwrap();
            assert!(error.message.starts_with("context_too_small"), "{error:?}");
            assert_eq!(*end(&mut run.envelopes), "failed");
        }
        runs.agree();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn context_too_small() {
    is_too_small(asks(Some(512), None, vec![])).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn more_than_the_assumed_window() {
    completes(asks(Some(BIG), None, large_call())).await;
}

/// The settings name no path. Without the question every request goes to messages-v1.
#[tokio::test(flavor = "multi_thread")]
async fn protocol_is_found() {
    let found = Script {
        path_in_url: false,
        ..script(vec![calls(vec![write("p1")])])
    };
    completes(found).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn setting_lowers_the_window() {
    is_too_small(asks(Some(BIG), Some(2_048), vec![])).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn setting_does_not_raise_the_window() {
    is_too_small(asks(Some(512), Some(BIG), vec![])).await;
}

/// An assumed window can shorten the history, but only a known one may refuse a request.
#[tokio::test(flavor = "multi_thread")]
async fn assumed_window_refuses_nothing() {
    completes(asks(None, None, large_call())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn silent_server_gets_the_window_of_the_settings() {
    completes(asks(None, Some(BIG), large_call())).await;
    is_too_small(asks(None, Some(2_048), vec![])).await;
}

/// One lookup for each run of a program: the two paths of the protocols until one answers, then the
/// window. The model list is only for a server that names no window.
#[tokio::test(flavor = "multi_thread")]
async fn server_is_asked_once() {
    for window in [Some(BIG), None] {
        for protocol in Protocol::BOTH {
            let script = asks(window, None, vec![calls(vec![write("p1")])]);
            let runs = Runs::of(protocol, &script).await;
            let mut once = vec!["/v1/messages"];
            if protocol == Protocol::ChatCompat {
                once.push("/v1/chat/completions");
            }
            once.push("/props");
            if window.is_none() {
                once.push("/v1/models");
            }
            assert_eq!(runs.tui.run.questions, once, "TUI");
            assert_eq!(runs.headless.unwrap().run.questions, once, "headless");
            assert_eq!(runs.api.questions, once, "local API");
        }
    }
}
