//! Kept output of a task is read back through the page reader, by its number.
use super::*;
use crate::state::conversation::results::RoundResults;
use crate::state::conversation::state::ConversationStreamUpdate;

/// A session of one folder. Every `ask` is one pulse of one call.
pub(super) struct Session {
    pub(super) manager: ConversationManager,
}

impl Session {
    pub(super) fn new(folder: &Path, task: &str, calls: &[serde_json::Value]) -> Self {
        let reply = |delta: serde_json::Value, finish: &str| {
            let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
            vec![format!("data: {chunk}\n\ndata: [DONE]\n\n")]
        };
        let mut replies = Vec::new();
        for (n, input) in calls.iter().enumerate() {
            let call = json!({"index":0,"id":format!("call_{n}"),"type":"function",
                "function":{"name":"read_file","arguments":input.to_string()}});
            replies.push(reply(json!({"tool_calls":[call]}), "tool_calls"));
            replies.push(reply(json!({"content":"end"}), "stop"));
        }
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(replies)));
        let mut manager = ConversationManager::new(client, ToolOperator::new(folder.into()));
        manager.bind_task(task, None);
        Self { manager }
    }

    /// What the model got, and what everybody else was shown.
    pub(super) async fn ask(&mut self) -> Result<(String, String)> {
        let before = self.manager.api_messages.len();
        let (updates, mut seen) = mpsc::unbounded_channel();
        self.manager
            .send_message("Read it".into(), Some(&updates))
            .await?;
        drop(updates);
        let mut shown = String::new();
        while let Some(update) = seen.recv().await {
            if let ConversationStreamUpdate::BlockStart {
                block: crate::state::StreamBlock::ToolResult { output, .. },
                ..
            } = update
            {
                shown = output;
            }
        }
        let sent = serde_json::to_string(&self.manager.api_messages[before..])?;
        Ok((sent, shown))
    }
}

pub(super) fn save(manager: &mut ConversationManager, id: &str, text: &str, room: usize) -> String {
    let mut round = RoundResults::new(true, room);
    let result = Ok(text.to_string());
    manager.add_result(
        id.into(),
        "search_files",
        &json!({}),
        &result,
        None,
        &mut round,
    )
}

pub(super) fn evidence(folder: &Path, task: &str) -> std::path::PathBuf {
    let state = crate::runtime::TaskState::state_dir_from(folder);
    state.join(format!("{task}.run")).join("evidence")
}

#[tokio::test(flavor = "multi_thread")]
async fn kept_output_is_read_back_by_number_after_a_restart() -> Result<()> {
    let temp = TempDir::new()?;
    let folder = temp.path();
    let mut first = Session::new(folder, "resume", &[]);
    save(&mut first.manager, "call_0", "one\ntwo\nthree", 6_000);
    // The same provider ID in a later pulse keeps the earlier number's output.
    save(&mut first.manager, "call_0", "four\nfive", 6_000);
    drop(first);

    let second = json!({"path":"result:1","offset":2,"limit":1});
    let calls = [second.clone(), json!({"path":"result:2"})];
    let mut again = Session::new(folder, "resume", &calls);
    let (sent, shown) = again.ask().await?;
    assert!(sent.contains("(result:1: line 2 of 3,"), "{sent}");
    assert!(sent.contains("next offset 3)\\ntwo"), "{sent}");
    assert_eq!(shown, "Read retained output.");
    let (sent, _) = again.ask().await?;
    assert!(sent.contains("four\\nfive"), "{sent}");

    let mut other = Session::new(folder, "other", std::slice::from_ref(&second));
    let (sent, _) = other.ask().await?;
    assert!(
        sent.contains("read_file did not run: result_unknown"),
        "{sent}"
    );

    std::fs::remove_file(evidence(folder, "resume").join("1"))?;
    let mut later = Session::new(folder, "resume", &[second]);
    let (sent, _) = later.ask().await?;
    assert!(
        sent.contains("read_file did not run: result_expired"),
        "{sent}"
    );
    Ok(())
}

#[test]
fn a_shortened_result_names_where_the_rest_is() {
    let temp = TempDir::new().unwrap();
    let mut session = Session::new(temp.path(), "long", &[]);
    let short = save(&mut session.manager, "a", "one\ntwo\n", 400);
    assert!(!short.contains("result:"), "{short}");
    let long = save(&mut session.manager, "b", &"long line\n".repeat(200), 400);
    assert!(
        long.contains("[read_file path \"result:2\" shows the retained output]"),
        "{long}"
    );
    assert!(long.chars().count() <= 400, "{}", long.chars().count());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_excerpt_of_a_large_result_is_checked_before_it_is_read() -> Result<()> {
    let temp = TempDir::new()?;
    let mut first = Session::new(temp.path(), "large", &[]);
    save(
        &mut first.manager,
        "a",
        &"0123456789\n".repeat(200_000),
        400,
    );
    let dir = evidence(temp.path(), "large");
    let index: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("index"))?)?;
    assert_ne!(index[0]["retained_sha256"], index[0]["sha256"]);

    let call = json!({"path":"result:1","limit":2});
    let mut again = Session::new(temp.path(), "large", &[call.clone(), call]);
    let (sent, _) = again.ask().await?;
    assert!(sent.contains("(result:1: lines 1-2 of "), "{sent}");

    // The same length, and one byte that is not the one that was stored.
    let mut bytes = std::fs::read(dir.join("1"))?;
    bytes[0] = b'9';
    std::fs::write(dir.join("1"), bytes)?;
    let (sent, _) = again.ask().await?;
    assert!(
        sent.contains("read_file did not run: result_expired"),
        "{sent}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_of_kept_output_is_not_a_read_of_a_file() -> Result<()> {
    use crate::tools::memory::Memory;
    use crate::tools::source::Version;
    let temp = TempDir::new()?;
    let mut first = Session::new(temp.path(), "authority", &[]);
    save(&mut first.manager, "a", "fn f() {}\n", 6_000);
    let mut again = Session::new(temp.path(), "authority", &[json!({"path":"result:1"})]);
    let (sent, _) = again.ask().await?;
    assert!(sent.contains("fn f() {}"), "{sent}");

    let folder = again.manager.tool_operator.working_dir().to_owned();
    let state = crate::runtime::TaskState::state_dir_from(&folder);
    let stored = crate::runtime::task_state::evidence::stored_file(&state, "authority", 1)?;
    let other = Version::of_bytes(b"other", &Memory::default());
    // `changed` answers for any file that the ledger holds a read of.
    assert!(!again.manager.tool_operator.reads().changed(&stored, &other));
    Ok(())
}
