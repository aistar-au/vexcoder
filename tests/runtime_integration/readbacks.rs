//! The model decides on its next step by what the next request says. So that request is what counts
//! here, not the event with the result.

use super::egress::prompt_tokens;
use super::provider::{End, Protocol, Step};
use super::surfaces::{headless, headless_with};
use super::{Call, calls, read, script, write};
use serde_json::{Value, json};

/// The calls that a request gives a result for, each with the text of its result, in order.
pub fn told(request: &Value) -> Vec<(String, String)> {
    match request {
        Value::Object(fields) => {
            let mut names = ["tool_call_id", "tool_use_id"].iter();
            match names.find_map(|name| fields.get(*name)) {
                Some(id) => {
                    let text = |value: &Value| value.as_str().unwrap().to_string();
                    vec![(text(id), text(&fields["content"]))]
                }
                None => fields.values().flat_map(told).collect(),
            }
        }
        Value::Array(items) => items.iter().flat_map(told).collect(),
        _ => Vec::new(),
    }
}

const LINES: usize = 40;

/// The last line is the one that matters.
fn line(number: usize) -> String {
    match number {
        LINES => format!("line {number}: error: the total is 41, not 42"),
        _ => format!("line {number:02} of a report that does not fit into one result as a whole"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_request_says_what_a_result_says() {
    let report: String = (1..=LINES).map(|number| line(number) + "\n").collect();
    let command = |arguments: &[&str]| json!({"command": "git", "args": arguments});
    let next = 38;
    let work: Vec<Call> = vec![
        (
            "p1",
            "write_file",
            json!({"path": "report.txt", "content": report}),
        ),
        (
            "p2",
            "run_command",
            command(&["grep", "--no-index", "line", "report.txt"]),
        ),
        (
            "p3",
            "run_command",
            command(&["diff", "--no-index", "in.txt", "report.txt"]),
        ),
        (
            "p4",
            "search_files",
            json!({"query": "line", "max_results": 20}),
        ),
        ("p5", "git_add", json!({"path": "in.txt"})),
        (
            "p6",
            "edit_file",
            json!({"path": "in.txt", "old_str": "beta", "new_str": "gamma"}),
        ),
        ("p7", "git_diff", json!({})),
        ("p8", "read_file", json!({"path": "report.txt"})),
        (
            "p9",
            "read_file",
            json!({"path": "report.txt", "offset": next}),
        ),
    ]
    .into_iter()
    .map(|(id, name, input)| (id, name, input.to_string()))
    .collect();
    let script = script(work.into_iter().map(|call| calls(vec![call])).collect());

    let mut wrong = Vec::new();
    for protocol in Protocol::BOTH {
        let run = headless_with(protocol, &script, &["-f"], "Check the report").await;
        let requests = run.run.requests;
        assert_eq!(requests.len(), 10, "{protocol:?}");
        let told: Vec<String> = told(&requests[9])
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        let [_, passed, failed, found, _, _, diff, first, second] = &told[..] else {
            panic!("{protocol:?}: {told:#?}");
        };
        let mut check = |right: bool, name: &str, text: &str| {
            if !right {
                wrong.push(format!("{protocol:?}, {name}:\n{text}"));
            }
        };
        let shown = |text: &str| -> Vec<usize> {
            let whole = |number: &usize| text.lines().any(|shown| shown.ends_with(&line(*number)));
            (1..=LINES).filter(whole).collect()
        };
        for (text, code, name) in [(passed, 0, "passed"), (failed, 1, "failed")] {
            let right = text.contains(&format!("exit_code: {code}")) && text.contains(&line(LINES));
            check(right, name, text);
        }
        check(shown(found).len() == 20, "found", found);
        check(
            diff.contains("-beta") && diff.contains("+gamma"),
            "diff",
            diff,
        );
        let part = format!("(report.txt: lines 1-{} of {LINES}, ", next - 1);
        let on = format!(", next offset {next})\n");
        let right =
            first.starts_with(&part) && first.contains(&on) && shown(first).into_iter().eq(1..next);
        check(right, "first part", first);
        check(
            shown(second).into_iter().eq(next..=LINES),
            "second part",
            second,
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// `-v` is the setting for a pulse that must not change files, with `-f` too. The words of the
/// task are no such setting.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_setting_forbids_every_change() {
    let script = script(vec![calls(vec![write("p1")])]);
    let task = "Correct out.txt. Do not change in.txt.";
    for protocol in Protocol::BOTH {
        for (options, may_change) in [(&["-f"][..], true), (&["-f", "-v"][..], false)] {
            let run = headless_with(protocol, &script, options, task).await.run;
            let offered = run.requests[0]["tools"].to_string().contains("write_file");
            assert_eq!(offered, may_change, "{protocol:?} {options:?}");
            assert_eq!(run.file.is_some(), may_change, "{protocol:?} {options:?}");
        }
    }
}

/// The model may take another step before it sends the complete call. The room that it was
/// promised stays until then and no longer, as far as the window has it, and there is one recovery.
#[tokio::test(flavor = "multi_thread")]
async fn the_room_for_a_cut_call_stays_until_the_call_is_complete() {
    let cut = |id| {
        let half = "{\"path\": \"out.txt\", \"content\": \"on".to_string();
        Step::Answer(vec![(id, "write_file", half)], End::Limit)
    };
    let step = |id| calls(vec![read(id)]);
    // Complete, but without the text for the file. That call is refused.
    let wrong = |id| {
        let input = json!({"path": "out.txt"}).to_string();
        calls(vec![(id, "write_file", input)])
    };
    let refused = [cut("p1"), wrong("p2"), calls(vec![write("p3")]), step("p4")];
    for protocol in Protocol::BOTH {
        let run = headless(protocol, &script(refused.to_vec())).await.run;
        let limits: Vec<usize> = run.requests.iter().map(limit).collect();
        let usual = limits[0];
        let wanted = [usual, usual * 2, usual * 2, usual, usual];
        assert_eq!(limits, wanted, "{protocol:?}");
        assert_eq!(run.file.as_deref(), Some("one\n"), "{protocol:?}");
    }

    let recovered = [
        step("p1"),
        cut("p2"),
        step("p3"),
        calls(vec![write("p4")]),
        step("p5"),
    ];
    let cut_again = [step("p1"), cut("p2"), step("p3"), cut("p4")];
    for protocol in Protocol::BOTH {
        for (steps, file) in [(&recovered[..], Some("one\n")), (&cut_again[..], None)] {
            let mut script = script(steps.to_vec());
            let large = headless(protocol, &script).await.run;
            let usual = limit(&large.requests[0]);
            // This window has one and a half times the usual limit left for the third request.
            let small_window = (prompt_tokens(&large.requests[2]) + usual * 3 / 2) * 16 / 15;
            let large_window = script.window.replace(small_window).unwrap();
            let small = headless(protocol, &script).await.run;

            for (run, window) in [(large, large_window), (small, small_window)] {
                let requests = &run.requests;
                let limits: Vec<usize> = requests.iter().map(limit).collect();
                let prompts: Vec<usize> = requests.iter().map(prompt_tokens).collect();
                let row = format!("{protocol:?}, {window}: {limits:?} after {prompts:?}");
                // Nothing is sent after the second cut.
                assert_eq!(limits.len(), if file.is_some() { 6 } else { 4 }, "{row}");
                assert_eq!(limits[..2], [usual; 2], "{row}");
                for (limit, prompt) in limits.iter().zip(&prompts).skip(2).take(2) {
                    let free = window - window / 16 - prompt;
                    match free < usual * 2 {
                        // The runtime estimates a prompt that the server has not counted yet.
                        true => assert!(limit.abs_diff(free) <= free / 20, "{free} left, {row}"),
                        false => assert_eq!(*limit, usual * 2, "{row}"),
                    }
                }
                assert!(limits[4..].iter().all(|limit| *limit == usual), "{row}");

                let promise = format!("You now have {} tokens.", limits[2]);
                assert!(requests[2].to_string().contains(&promise), "{row}");
                // Only the complete call ran, once, and the next request has its result.
                assert_eq!(run.file.as_deref(), file, "{row}");
                for (request, written) in requests.iter().zip([0, 0, 0, 0, 1, 1]) {
                    let told = told(request);
                    let results = told.iter().filter(|(_, text)| text.contains("out.txt"));
                    assert_eq!(results.count(), written, "{told:#?}");
                }
            }
        }
    }
}

fn limit(request: &Value) -> usize {
    request["max_tokens"].as_u64().unwrap() as usize
}
