//! Each refused call may be corrected once. The next refused call of the same tool counts as that
//! correction, and a refused call of another tool has its own chance.
use super::broken_arguments::{left_behind, left_behind_by};
use super::corrected_arguments::answers;
use super::cut_answers::ended;
use super::*;

const WRITE: (&str, &str) = ("write_file", r#"{"path":"a.txt","content":"new"}"#);
const WRITE_WRONG: (&str, &str) = ("write_file", r#"{"path":"a.txt"}"#);
const WRITE_BROKEN: (&str, &str) = ("write_file", "write a.txt");
const LIST: (&str, &str) = ("list_dir", "{}");
const READ_WRONG: (&str, &str) = ("read_file", r#"{"path":7}"#);
/// The check accepts this call. It runs and fails.
const READ_FAILS: (&str, &str) = ("read_file", r#"{"path":"no.txt"}"#);

/// One answer with these calls, over one of the protocols.
fn answer(protocol: usize, calls: &[(&str, &str)]) -> Vec<String> {
    let inputs: Vec<_> = calls.iter().map(|(_, input)| json!(input)).collect();
    let mut frames = answers(&inputs.iter().collect::<Vec<_>>())[protocol].clone();
    let mut names = calls.iter().map(|(name, _)| format!("\"{name}\""));
    for frame in &mut frames {
        if frame.contains("\"write_file\"") {
            *frame = frame.replace("\"write_file\"", &names.next().unwrap());
        }
    }
    assert_eq!(names.next(), None);
    frames
}

/// Runs these answers and an end of the pulse on both protocols, which must leave the same behind.
async fn both(
    policy: PulseToolPolicy,
    allowed: bool,
    sent: &[&[(&str, &str)]],
) -> Result<serde_json::Value> {
    let mut seen = Vec::new();
    for protocol in 0..2 {
        let mut sent: Vec<_> = sent.iter().map(|calls| answer(protocol, calls)).collect();
        sent.push(ended(vec![], "end_turn"));
        seen.push(left_behind_by(policy, allowed, sent).await?);
    }
    assert_eq!(seen[0], seen[1], "the two protocols");
    Ok(seen.remove(0))
}

async fn goes_on(sent: &[&[(&str, &str)]]) -> Result<serde_json::Value> {
    let left = both(PulseToolPolicy::Default, true, sent).await?;
    assert_eq!(left["pulse"]["type"], "completed", "{left:#}");
    each_call_has_its_result(&left, sent);
    Ok(left)
}

/// The pulse fails at the last of these answers, in which no call runs.
async fn ends_at_the_last(sent: &[&[(&str, &str)]], tool: &str) -> Result<serde_json::Value> {
    let left = both(PulseToolPolicy::Default, true, sent).await?;
    let end = left["returned"]["Err"].as_str().expect("the pulse went on");
    let start = format!("Wrong tool arguments twice. {tool} did not run: ");
    assert!(end.starts_with(&start), "{end}");
    assert_eq!(left["pulse"]["message"], end);
    let answers = left["told"].as_array().unwrap();
    let answers = answers.iter().filter(|m| m["role"] == "assistant").count();
    assert_eq!(answers, sent.len() - 1, "{left:#}");
    Ok(left)
}

/// A refused call keeps its own identity, and its result names it.
fn each_call_has_its_result(left: &serde_json::Value, sent: &[&[(&str, &str)]]) {
    let entries = left["calls"].as_array().unwrap();
    let names = |kind: &str, field: &str| {
        let of_kind = entries.iter().filter(|entry| entry["kind"] == kind);
        let mut names: Vec<_> = of_kind.map(|e| e[field].to_string()).collect();
        names.sort();
        names
    };
    let calls = names("tool_call", "id");
    assert_eq!(calls, names("tool_result", "tool_call_id"), "{left:#}");
    let mut different = calls.clone();
    different.dedup();
    assert_eq!(different.len(), sent.concat().len(), "{left:#}");
}

#[tokio::test]
async fn plan_05_another_tool_has_its_own_chance() -> Result<()> {
    let left = goes_on(&[&[WRITE_BROKEN], &[READ_WRONG], &[WRITE], &[LIST]]).await?;
    assert_eq!((&left["asked"], &left["files"]), (&json!(1), &json!(1)));
    Ok(())
}

#[tokio::test]
async fn plan_05_another_tool_between_two_refused_calls_gives_no_new_chance() -> Result<()> {
    for last in [WRITE_WRONG, WRITE_BROKEN] {
        let sent: [&[_]; 3] = [&[WRITE_BROKEN], &[READ_WRONG], &[last]];
        let left = ends_at_the_last(&sent, "write_file").await?;
        assert_eq!((&left["asked"], &left["files"]), (&json!(0), &json!(0)));
        // The reason is that of the tool that was refused again, also beside another refused call.
        let sent: [&[_]; 2] = [&[WRITE_BROKEN], &[READ_WRONG, last, WRITE]];
        let left = ends_at_the_last(&sent, "write_file").await?;
        assert_eq!((&left["asked"], &left["files"]), (&json!(0), &json!(0)));
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_two_refused_calls_of_one_answer_have_a_chance_each() -> Result<()> {
    let left = goes_on(&[&[WRITE_WRONG, WRITE_BROKEN], &[WRITE, WRITE]]).await?;
    assert_eq!((&left["asked"], &left["files"]), (&json!(2), &json!(1)));
    let sent: [&[_]; 2] = [&[WRITE_WRONG, WRITE_BROKEN], &[WRITE, WRITE_WRONG]];
    let left = ends_at_the_last(&sent, "write_file").await?;
    assert_eq!((&left["asked"], &left["files"]), (&json!(0), &json!(0)));
    Ok(())
}

#[tokio::test]
async fn plan_05_only_a_round_without_a_refused_call_gives_the_chance_again() -> Result<()> {
    goes_on(&[&[WRITE_BROKEN], &[LIST], &[WRITE_BROKEN], &[WRITE]]).await?;
    // A call that ran and failed was accepted by the check. It is no refused call.
    goes_on(&[&[WRITE_BROKEN], &[READ_FAILS], &[WRITE_BROKEN], &[WRITE]]).await?;
    goes_on(&[&[READ_FAILS], &[READ_WRONG], &[LIST]]).await?;
    let sent: [&[_]; 3] = [&[WRITE_BROKEN], &[LIST, READ_WRONG], &[WRITE_BROKEN]];
    ends_at_the_last(&sent, "write_file").await?;
    Ok(())
}

#[tokio::test]
async fn plan_05_two_names_of_one_tool_are_one_tool() -> Result<()> {
    let sent: [&[_]; 2] = [&[("bash", "{}")], &[("run_command", "{}")]];
    let left = ends_at_the_last(&sent, "run_command").await?;
    assert_eq!(left["asked"], 0, "{left:#}");
    Ok(())
}

/// The runtime refuses a right call because this pulse may only change tests. That is no correction.
#[tokio::test]
async fn plan_05_a_call_that_a_rule_refuses_uses_no_chance() -> Result<()> {
    let policy = PulseToolPolicy::TestsOnlyMutations;
    let left = both(policy, true, &[&[WRITE], &[WRITE_BROKEN], &[LIST]]).await?;
    assert_eq!(left["pulse"]["type"], "completed", "{left:#}");
    let blocked = left["calls"][1]["output"].as_str().unwrap();
    assert!(
        blocked.starts_with("Dropped non-test patch target"),
        "{blocked}"
    );
    assert_eq!((&left["asked"], &left["files"]), (&json!(0), &json!(0)));
    Ok(())
}

/// The user denies a right call. That is no correction either.
#[tokio::test]
async fn plan_05_a_call_that_the_user_denies_uses_no_chance() -> Result<()> {
    let sent: [&[_]; 3] = [&[WRITE], &[WRITE_BROKEN], &[LIST]];
    let left = both(PulseToolPolicy::Default, false, &sent).await?;
    assert_eq!(left["pulse"]["type"], "completed", "{left:#}");
    let denied = left["calls"][1]["output"].as_str().unwrap();
    assert!(denied.starts_with("Stopped: approval denied"), "{denied}");
    assert_eq!((&left["asked"], &left["files"]), (&json!(1), &json!(0)));
    Ok(())
}

/// Wrong calls of two tools in turn come to an end, and none of them runs.
#[tokio::test]
async fn plan_05_wrong_calls_in_turn_end() -> Result<()> {
    for protocol in 0..2 {
        let wrong = [WRITE_BROKEN, READ_WRONG].into_iter().cycle().take(40);
        let left = left_behind(wrong.map(|call| answer(protocol, &[call])).collect()).await?;
        assert_eq!(left["pulse"]["type"], "failed", "{left:#}");
        assert_eq!(left["calls"].as_array().unwrap().len(), 6, "{left:#}");
        assert_eq!((&left["asked"], &left["files"]), (&json!(0), &json!(0)));
    }
    Ok(())
}

/// The next request has the call itself, if there is room for it. The reason does not bring its
/// text once more.
#[tokio::test]
async fn plan_05_large_refused_arguments_are_told_once() -> Result<()> {
    let text = "0123456789abcdef".repeat(4_096);
    for input in [
        json!({ "path": "a.txt", "content": text, "mode": "x" }),
        json!({ "content": text }),
        json!({ "path": [text], "content": "new" }),
        json!({ "path": "a.txt", "content": { "text": text } }),
    ] {
        let large = input.to_string();
        let large = ("write_file", large.as_str());
        let left = goes_on(&[&[large], &[WRITE]]).await?;
        assert_eq!((&left["asked"], &left["files"]), (&json!(1), &json!(1)));
        let told = left["told"].to_string();
        assert!(told.matches("0123456789abcdef").count() <= 4_096);
        let reason = left["calls"][1]["output"].as_str().unwrap();
        assert!(!reason.contains("0123456789abcdef"), "{reason}");
        assert!(
            reason.contains("did not run: ") && reason.len() < 400,
            "{reason}"
        );

        let left = both(PulseToolPolicy::Default, true, &[&[large], &[large]]).await?;
        let end = left["returned"]["Err"].as_str().expect("the pulse went on");
        assert!(end.starts_with("Wrong tool arguments twice. "), "{end}");
        assert!(
            !end.contains("0123456789abcdef") && end.len() < 400,
            "{end}"
        );
        assert_eq!((&left["asked"], &left["files"]), (&json!(0), &json!(0)));
    }
    Ok(())
}

/// Nobody is asked about a tool that the request did not offer, and it does not run.
#[tokio::test]
async fn a_tool_that_was_not_offered_does_not_run() -> Result<()> {
    use crate::runtime::backend::ToolSet;
    for protocol in 0..2 {
        let sent = vec![answer(protocol, &[WRITE]), ended(vec![], "end_turn")];
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(sent)))
            .with_tools(ToolSet::Targeted(Vec::new()));
        let dir = TempDir::new()?;
        let files = ToolOperator::new(dir.path().to_path_buf());
        let mut manager = ConversationManager::new(client, files);
        let (updates, mut seen) = mpsc::unbounded_channel();
        manager
            .send_message("Write it".into(), Some(&updates))
            .await?;
        let history = serde_json::to_string(&manager.api_messages)?;
        assert!(
            history.contains("not available here. Use read_file, "),
            "{history}"
        );
        assert!(!dir.path().join("a.txt").exists());
        while let Ok(update) = seen.try_recv() {
            assert!(!matches!(update, UiUpdate::ToolApprovalRequest(_)));
        }
    }
    Ok(())
}
