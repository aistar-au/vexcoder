use super::git_output::run;
use super::result_pages::{Session, evidence};
use super::*;
use crate::runtime::UiUpdate;
use crate::state::conversation::core::{CompletedToolCall, Produced};
use crate::state::conversation::results::RoundResults;
use crate::state::conversation::state::ConversationStreamUpdate;
use crate::state::{StreamBlock, ToolStatus};
use crate::test_support::TaskRun;

fn published(writer: &mut TaskRun, n: usize, call: StreamBlock, result: StreamBlock) -> String {
    for (j, block) in [call, result].into_iter().enumerate() {
        let index = (n - 1) * 2 + j;
        writer
            .ingest(
                UiUpdate::StreamBlockStart { index, block },
                Default::default(),
            )
            .unwrap();
        writer
            .ingest(UiUpdate::StreamBlockComplete { index }, Default::default())
            .unwrap();
    }
    let outputs: Vec<_> = writer
        .drain()
        .into_iter()
        .filter_map(|f| {
            let v: serde_json::Value = serde_json::from_str(f.json()).unwrap();
            v["signal"]["output"].as_str().map(str::to_owned)
        })
        .collect();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[tokio::test]
async fn maximum_git_pages_publish_every_retained_byte_once() -> Result<()> {
    // Isolate the history limit from other tests in the same process.
    let key = "VEX_MAX_TOOL_RESULT_HISTORY_CHARS";
    if std::env::var(key).as_deref() != Ok("40000") {
        let status = std::process::Command::new(std::env::current_exe()?)
            .arg("git_output_max::maximum_git_pages_publish_every_retained_byte_once")
            .arg("--nocapture")
            .env(key, "40000")
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    let max = crate::state::conversation::history::resolve_history_limits(false)
        .max_tool_result_history_chars;
    assert_eq!(max, 40_000);
    let mut shortened = 0;
    let mut nested = 0;
    for native in [true, false] {
        let tmp = TempDir::new()?;
        let root = dunce::canonicalize(tmp.path())?;
        crate::test_support::git::init_repo(&root);
        let path = root.join("tracked.txt");
        std::fs::write(&path, "a中🦀\r\n".repeat(112_000))?;
        let mut manager = Session::new(&root, "page", &[]).manager;
        let original = manager.tool_operator.git_diff(false, None)?;
        let diff = crate::runtime::task_state::evidence::retained(&original);
        assert!(original.len() > 1024 * 1024 && diff.contains("中🦀\r\n"));
        assert!(diff.len() <= 1024 * 1024 && diff.len() > 1024 * 1024 - 4);
        let starts = crate::git::started(&root);
        std::fs::write(&path, "changed")?;
        let mut writer = TaskRun::local("page".to_owned());
        writer.begin(1, "show changes".into()).unwrap();
        let mut output = String::new();
        let mut cursor: Option<String> = None;
        let mut count = 0;
        loop {
            count += 1;
            assert!(count <= 100);
            let id = format!("tx_{count}_0001");
            let (name, input, data) = if let Some(token) = cursor.as_ref() {
                (
                    "git_output",
                    json!({"cursor":token}),
                    run(&manager, token).await?,
                )
            } else {
                ("git_diff", json!({}), original.clone())
            };
            let mut round = RoundResults::new(native, max);
            let (tx, mut rx) = mpsc::unbounded_channel();
            let call = CompletedToolCall::new(&id, name, &input, Ok(data), Produced::default());
            manager.complete_call(call, &mut round, Some(&tx));
            assert_eq!(manager.results.numbers.get(&id), Some(&1));
            drop(tx);
            let mut result = None;
            while let Some(update) = rx.recv().await {
                if let ConversationStreamUpdate::BlockStart {
                    block: b @ StreamBlock::ToolResult { .. },
                    ..
                } = update
                {
                    result = Some(b);
                }
            }
            let block = StreamBlock::ToolCall {
                id: id.clone(),
                name: name.into(),
                input,
                status: ToolStatus::Pending,
            };
            let frame = published(&mut writer, count, block, result.unwrap());
            let message = round.message();
            if let Content::Text(t) = &message.content {
                assert!(t.len() <= 16 * 1024);
            }
            let page = match &message.content {
                Content::Text(t) => t.strip_prefix(&format!("tool_result {name}:\n")).unwrap(),
                Content::Blocks(bs) => match &bs[0] {
                    ContentBlock::ToolResult { content, .. } => content,
                    _ => panic!(),
                },
            };
            let (header, body) = page.split_once('\n').unwrap();
            assert!(header.starts_with(&format!(
                "Git page tx_1_0001:{}/{} ",
                output.len(),
                diff.len()
            )));
            assert!(!page.contains("result:") && !body.is_empty());
            if frame != page || frame.len() > 16 * 1024 || frame.contains('…') {
                shortened += 1;
            }
            output.push_str(body);
            cursor = if header.ends_with(" END") {
                None
            } else {
                let token = header
                    .split_once("git_output cursor ")
                    .expect("continuation")
                    .1;
                assert!(token.starts_with(&format!("tx_1_0001:{}:", output.len())));
                Some(token.to_owned())
            };
            manager.api_messages.push(message);
            manager.round = round;
            manager.accept_results();
            if cursor.is_none() {
                break;
            }
        }
        let folder = evidence(&root, "page");
        let refs: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(folder.join("index"))?)?;
        assert_eq!(refs[0]["tool"], "git_diff");
        nested += refs.len() - 1;
        assert!(!folder.join("2").exists());
        assert!(count > 64);
        assert_eq!(std::fs::read(folder.join("1"))?, diff.as_bytes());
        assert!(output.as_bytes() == diff.as_bytes());
        assert_eq!(crate::git::started(&root), starts);
    }
    assert_eq!((shortened, nested), (0, 0));
    Ok(())
}
