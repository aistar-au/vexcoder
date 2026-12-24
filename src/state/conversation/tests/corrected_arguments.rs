//! The model may correct a call with wrong or broken arguments once, on both protocols.
use super::broken_arguments::{chat_call, left_behind, messages_whole};
use super::cut_answers::{call, ended};
use super::*;

/// One answer with these calls, the same on both protocols.
pub(super) fn answers(inputs: &[&serde_json::Value]) -> [Vec<String>; 2] {
    let (mut chat, mut messages) = (Vec::new(), ended(call("write_file", ""), "tool_use"));
    let end = messages.split_off(4);
    messages.truncate(1);
    for (index, input) in inputs.iter().enumerate() {
        let id = format!("p{index}");
        let at = |frame: String| {
            let mut frame: serde_json::Value =
                serde_json::from_str(&frame["data: ".len()..]).unwrap();
            if let Some(call) = frame.pointer_mut("/choices/0/delta/tool_calls/0") {
                call["index"] = json!(index);
                call["id"] = json!(id);
            } else {
                frame["index"] = json!(index);
                if let Some(block) = frame.get_mut("content_block") {
                    block["id"] = json!(id);
                }
            }
            format!("data: {frame}")
        };
        let mut whole = chat_call((*input).clone());
        chat.truncate(index);
        chat.push(at(whole.remove(0)));
        chat.extend(whole);
        let whole = match input.as_str() {
            Some(text) => call("write_file", text),
            None => messages_whole(input)[..3].to_vec(),
        };
        messages.extend(whole.into_iter().skip(1).map(at));
    }
    messages.extend(end);
    [chat, messages]
}

const WHOLE: &str = r#"{"path":"a.txt","content":"new"}"#;

/// What was sent, the arguments in the document and what the model is told.
fn wrong_arguments() -> Vec<(serde_json::Value, serde_json::Value, &'static str)> {
    let none = json!({});
    let broken = "incomplete_tool_arguments: its arguments were broken, not one whole JSON object";
    let mut rows = vec![
        (
            json!(r#"{"path":"a.txt"}"#),
            json!({"path":"a.txt"}),
            "\"content\" is a required property",
        ),
        (
            json!(r#"{"content":"new"}"#),
            json!({"content":"new"}),
            "\"path\" is a required property",
        ),
        (
            json!(r#"{"path":7,"content":"new"}"#),
            json!({"path":7,"content":"new"}),
            "path: value is not of type \"string\"",
        ),
        (
            json!(r#"{"path":"a.txt","content":"new","mode":"x"}"#),
            json!({"path":"a.txt","content":"new","mode":"x"}),
            "'mode' was unexpected",
        ),
    ];
    for text in [
        "write a.txt",
        r#"{"path":"a.txt","con"#,
        r#"["a.txt","new"]"#,
        "null",
    ] {
        rows.push((json!(text), none.clone(), broken));
    }
    // A value in one piece is no text, so nothing has to be parsed to refuse it.
    for value in [json!(["a.txt", "new"]), json!(7)] {
        rows.push((value, none.clone(), broken));
    }
    rows
}

#[tokio::test]
async fn plan_05_wrong_arguments_may_be_corrected_once_on_both_protocols() -> Result<()> {
    let whole = json!(WHOLE);
    for (sent, kept, told) in wrong_arguments() {
        let (wrong, right) = (answers(&[&sent]), answers(&[&whole]));
        let mut seen = Vec::new();
        for (wrong, right) in wrong.into_iter().zip(right) {
            let done = ended(vec![], "end_turn");
            let left = left_behind(vec![wrong.clone(), right, done]).await?;
            assert_eq!(left["pulse"]["type"], "completed", "{sent}: {left:#}");
            assert_eq!(
                (&left["asked"], &left["files"]),
                (&json!(1), &json!(1)),
                "{sent}"
            );
            let calls = left["calls"].as_array().unwrap();
            let [first, refusal, second, result] = &calls[..] else {
                panic!("{sent}: {left:#}");
            };
            assert_eq!(first["input"], kept, "{sent}: {left:#}");
            assert_eq!(first["status"], "error", "{sent}: {left:#}");
            assert_eq!(refusal["is_error"], true, "{sent}: {left:#}");
            let reason = refusal["output"].as_str().unwrap();
            assert!(reason.contains(told), "{sent}: {reason}");
            assert_eq!(
                reason.contains("I need the target file path"),
                told.starts_with("\"path\"")
            );
            assert_eq!(second["status"], "complete", "{sent}: {left:#}");
            assert_eq!(result["is_error"], false, "{sent}: {left:#}");
            assert_ne!(first["id"], second["id"], "a corrected call is a new call");
            assert!(
                left["told"][2].to_string().contains("did not run"),
                "{left:#}"
            );

            // The second one ends the pulse. No third request is made and nothing runs.
            let left_twice = left_behind(vec![wrong.clone(), wrong]).await?;
            let end = left_twice["returned"]["Err"].as_str().unwrap();
            assert!(end.starts_with("Wrong tool arguments twice. "), "{end}");
            assert!(end.ends_with(reason), "{sent}: {end}");
            assert_eq!(left_twice["pulse"]["message"], end);
            assert_eq!(
                (&left_twice["asked"], &left_twice["files"]),
                (&json!(0), &json!(0))
            );
            let calls = left_twice["calls"].as_array().unwrap();
            assert_eq!(
                calls.len(),
                4,
                "each refused call has its result: {left_twice:#}"
            );
            seen.push((left, left_twice));
        }
        assert_eq!(seen[0], seen[1], "{sent}: the two protocols");
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_a_right_call_beside_a_broken_one_runs_once() -> Result<()> {
    let (whole, broken) = (json!(WHOLE), json!("write a.txt"));
    let other = json!(r#"{"path":"b.txt","content":"new"}"#);
    let first = answers(&[&whole, &broken]);
    let mut seen = Vec::new();
    for (first, second) in first.into_iter().zip(answers(&[&other])) {
        let left = left_behind(vec![first.clone(), second, ended(vec![], "end_turn")]).await?;
        assert_eq!(
            (&left["asked"], &left["files"]),
            (&json!(2), &json!(2)),
            "{left:#}"
        );
        let left_twice = left_behind(vec![first.clone(), first]).await?;
        // In the answer that ends the pulse the right call does not run either.
        assert_eq!(
            (&left_twice["asked"], &left_twice["files"]),
            (&json!(1), &json!(1))
        );
        let calls = left_twice["calls"].as_array().unwrap();
        assert!(
            calls.iter().all(|call| call["status"] != "pending"),
            "{left_twice:#}"
        );
        seen.push((left, left_twice));
    }
    assert_eq!(seen[0], seen[1], "the two protocols");
    Ok(())
}

#[tokio::test]
async fn plan_05_a_cut_call_and_a_broken_call_get_one_more_request_each() -> Result<()> {
    let cut = || ended(call("write_file", WHOLE), "max_tokens");
    let wrong = || ended(call("write_file", "write a.txt"), "tool_use");
    let right = || ended(call("write_file", WHOLE), "tool_use");
    let done = || ended(vec![], "end_turn");
    for answers in [
        vec![cut(), wrong(), right(), done()],
        vec![wrong(), cut(), right(), done()],
    ] {
        let left = left_behind(answers).await?;
        assert_eq!(left["pulse"]["type"], "completed", "{left:#}");
    }
    // A cut call between two refused ones gives no new chance.
    for answers in [
        vec![wrong(), cut(), wrong()],
        vec![cut(), wrong(), wrong()],
        vec![wrong(), cut(), cut()],
    ] {
        let left = left_behind(answers).await?;
        assert_eq!(left["pulse"]["type"], "failed", "{left:#}");
        assert_eq!(left["files"], 0, "{left:#}");
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_a_call_that_never_closed_is_not_corrected() -> Result<()> {
    let [chat, messages] = answers(&[&json!("write a.txt")]);
    let mut open = messages.clone();
    open.remove(3);
    // Neither has the end of the call. The last one is told that the answer is whole.
    let (object, block) = (
        "Tool arguments did not form an object",
        "The block of a tool call did not close",
    );
    for (answer, reason) in [
        (chat[..1].to_vec(), object),
        (messages[..3].to_vec(), block),
        (open, block),
    ] {
        let end = format!("stream error (incomplete_tool_arguments): {reason}");
        let left = left_behind(vec![answer, ended(vec![], "end_turn")]).await?;
        assert_eq!(left["returned"]["Err"], end, "{left:#}");
        assert_eq!(left["told"].as_array().unwrap().len(), 1, "{left:#}");
        assert_eq!(left["calls"].as_array().unwrap().len(), 1, "{left:#}");
        assert_eq!(left["files"], 0, "{left:#}");
    }
    Ok(())
}

/// Calls in turn, where `None` is a refused one and a number the file that a right one writes.
fn in_turn(calls: impl Iterator<Item = Option<usize>>, protocol: usize) -> Vec<Vec<String>> {
    calls
        .map(|file| {
            let input = match file {
                Some(n) => json!({ "path": format!("{n}.txt"), "content": "new" }).to_string(),
                None => "write a.txt".to_string(),
            };
            answers(&[&json!(input)])[protocol].clone()
        })
        .collect()
}

#[tokio::test]
async fn plan_05_accepted_calls_give_the_chance_again() -> Result<()> {
    let most = super::super::history::resolve_max_tool_rounds(true);
    for protocol in 0..2 {
        let calls = [None, Some(0), Some(1), Some(2), None, Some(3)];
        let mut sent = in_turn(calls.into_iter(), protocol);
        sent.push(ended(vec![], "end_turn"));
        let left = left_behind(sent).await?;
        assert_eq!(left["pulse"]["type"], "completed", "{:#}", left["pulse"]);
        assert_eq!(left["files"], 4);

        // Without an end, the limit of the rounds is the end.
        let calls = (0..=most).map(|n| (n % 2 == 1).then_some(n));
        let left = left_behind(in_turn(calls, protocol)).await?;
        assert_eq!(
            left["pulse"]["type"], "max_turns_reached",
            "{:#}",
            left["pulse"]
        );
        assert_eq!(left["files"], most / 2);
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_a_correction_counts_as_a_tool_round() -> Result<()> {
    let most = super::super::history::resolve_max_tool_rounds(true);
    for protocol in 0..2 {
        // The limit adds one last request, and no call of its answer runs. A request after that
        // would find no answer and fail.
        let calls = std::iter::once(None).chain((0..most).map(Some));
        let left = left_behind(in_turn(calls, protocol)).await?;
        assert_eq!(
            left["pulse"]["type"], "max_turns_reached",
            "{:#}",
            left["pulse"]
        );
        // The correction was one of the rounds.
        assert_eq!(left["files"], most - 1);
    }
    Ok(())
}
