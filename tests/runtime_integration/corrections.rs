//! Wrong arguments may be corrected once, and every surface shows the same.
use super::*;

const BROKEN: &str = "write out.txt";

fn wrong(id: &'static str, arguments: &str) -> Step {
    calls(vec![(id, "write_file", arguments.to_string())])
}

/// The text of each result, in order.
fn results(run: &Run) -> Vec<String> {
    let doc = document(&run.envelopes);
    let entries = doc.completed_turns[0].entries.iter();
    let output = |entry: &PulseEntry| match entry {
        PulseEntry::ToolResult { output, .. } => Some(output.clone()),
        _ => None,
    };
    entries.filter_map(output).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_call_then_a_right_one() {
    for arguments in [BROKEN, r#"{"path": "out.txt"}"#] {
        let steps = vec![wrong("p1", arguments), calls(vec![write("p2")])];
        row(script(steps), |runs| {
            assert_eq!(ends(&runs.tui.run), [Error, Complete]);
            assert_eq!(runs.tui.saved.status, TaskStatus::Ready);
            assert_eq!(runs.tui.run.file.as_deref(), Some("one\n"));
            assert_eq!(runs.tui.run.requests.len(), 3);
            let kinds = kinds(&runs.api.envelopes);
            assert!(!kinds.iter().any(|kind| kind == "error"), "{kinds:?}");
            assert!(results(&runs.api)[0].contains("write_file did not run"));
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_wrong_calls_end_the_pulse() {
    let broken = "write_file did not run: incomplete_tool_arguments: its arguments were broken, not one whole JSON object";
    let missing = "write_file did not run: \"content\" is a required property";
    for (arguments, said) in [(BROKEN, broken), (r#"{"path": "out.txt"}"#, missing)] {
        let steps = vec![wrong("p1", arguments), wrong("p2", arguments)];
        let twice = Script {
            errors: 1,
            ..script(steps)
        };
        row(twice, |runs| {
            assert_eq!(ends(&runs.tui.run), [Error, Error]);
            // The first refusal is shown as text, as before. The second one is the error.
            runs.tui.said = said;
            assert_eq!(results(&runs.tui.run), [said, said]);
            assert_eq!(runs.tui.saved.status, TaskStatus::Failed);
            assert_eq!(runs.tui.run.file, None);
            assert_eq!(runs.tui.run.requests.len(), 2);
            let ends = kinds(&runs.api.envelopes);
            let ends = ends.iter().filter(|kind| *kind == "pulse_end");
            assert_eq!(ends.count(), 1, "one end");
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_calls_of_two_tools() {
    let read = || calls(vec![("p2", "read_file", r#"{"path": 7}"#.to_string())]);
    let both_right = vec![
        wrong("p1", BROKEN),
        read(),
        calls(vec![write("p3"), super::read("p4")]),
    ];
    // Both refusals are shown as text, as before.
    let said = "write_file did not run: incomplete_tool_arguments: its arguments were broken, not one whole JSON objectread_file did not run: path: value is not of type \"string\"";
    row(script(both_right), |runs| {
        runs.tui.said = said;
        assert_eq!(ends(&runs.tui.run), [Error, Error, Complete, Complete]);
        assert_eq!(runs.tui.saved.status, TaskStatus::Ready);
        assert_eq!(runs.tui.run.file.as_deref(), Some("one\n"));
    })
    .await;
    let again = vec![wrong("p1", BROKEN), read(), wrong("p3", BROKEN)];
    let again = Script {
        errors: 1,
        ..script(again)
    };
    row(again, |runs| {
        runs.tui.said = said;
        assert_eq!(ends(&runs.tui.run), [Error, Error, Error]);
        assert_eq!(runs.tui.run.requests.len(), 3);
        assert_eq!(runs.tui.run.file, None);
    })
    .await;
}
