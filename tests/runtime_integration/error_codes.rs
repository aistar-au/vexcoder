//! The code of an error is the same from the place where it begins to the events of a surface.
use super::*;
use vexcoder::runtime::RuntimeSignal;

/// The code and the text of the first error.
fn first_error(run: &Run) -> (String, String) {
    let error = |envelope: &vexcoder::runtime::RuntimeEnvelope| match &envelope.signal {
        RuntimeSignal::Error { code, message, .. } => Some((code.clone(), message.clone())),
        _ => None,
    };
    run.envelopes.iter().find_map(error).expect("no error")
}

/// The local API and the updates of the TUI must give this code, and headless the same text.
async fn gives(script: Script, code: &str, text: &str) {
    for protocol in Protocol::BOTH {
        let mut runs = Runs::of(protocol, &script).await;
        for run in [&runs.tui.run, &runs.api] {
            let (now, message) = first_error(run);
            assert_eq!(now, code, "{protocol:?}: {message}");
            assert!(message.starts_with(text), "{protocol:?}: {message}");
            assert_eq!(run.file, None);
        }
        assert_eq!(*end(&mut runs.api.envelopes), "failed");
        assert_eq!(first_error(&runs.tui.run), first_error(&runs.api));
        let records = json!(runs.headless.unwrap().records).to_string();
        assert!(records.contains(text), "{protocol:?}: {records}");
    }
}

/// The provider's stream is refused, and the conversation then refuses its call.
fn two_errors(step: Step) -> Script {
    Script {
        errors: 2,
        ..script(vec![step])
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn arguments_that_are_too_large() {
    let large = json!({"path": "out.txt", "content": "a".repeat(1_048_576)}).to_string();
    let code = "tool_arguments_too_large";
    let text = "stream error (tool_arguments_too_large): ";
    gives(
        two_errors(calls(vec![("p1", "write_file", large)])),
        code,
        text,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn answer_that_is_lost() {
    let lost = Step::Answer(vec![write("p1")], End::Lost);
    let text = "stream error (incomplete_stream): ";
    gives(two_errors(lost), "incomplete_stream", text).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn call_that_is_cut_twice() {
    let cut = |id| {
        let half = "{\"path\": \"out.txt\", \"content\": \"on".to_string();
        Step::Answer(vec![(id, "write_file", half)], End::Limit)
    };
    let twice = script(vec![cut("p1"), cut("p2")]);
    gives(twice, "incomplete_tool_call", "incomplete_tool_call: ").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn window_that_is_too_small() {
    let small = Script {
        window: Some(512),
        ..script(vec![])
    };
    gives(small, "context_too_small", "context_too_small: ").await;
}

/// An error that has no code of its own keeps the general one.
#[tokio::test(flavor = "multi_thread")]
async fn error_without_its_own_code() {
    let wrong = |id| calls(vec![(id, "write_file", "write out.txt".to_string())]);
    let twice = script(vec![wrong("p1"), wrong("p2")]);
    gives(twice, "runtime_error", "Wrong tool arguments twice").await;
}
