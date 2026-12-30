use super::reading::Reader;
use super::*;
use crate::state::StreamBlock;
use crate::state::conversation::core::Produced;
use crate::test_support::{ENV_LOCK, EnvRestore};
use std::sync::Mutex;

#[tokio::test]
async fn unknown_write_ends_the_turn_and_skips_the_rest_of_the_round() -> Result<()> {
    let lock = ENV_LOCK.lock().await;
    let _timeout = EnvRestore::capture(&lock, "VEX_TOOL_TIMEOUT_SECS");
    lock.set_var("VEX_TOOL_TIMEOUT_SECS", "2");
    let dir = TempDir::new()?;
    let mut files = ToolOperator::new(dir.path().into());
    let (release, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(resume);
    files.after_claim = Some(Arc::new(move || {
        let _ = resume.lock().unwrap().recv_timeout(Duration::from_secs(12));
    }));
    let replies = vec![
        super::call_bindings::chat(
            &[
                (
                    "first",
                    "write_file",
                    r#"{"path":"a.rs","content":"first"}"#,
                ),
                (
                    "second",
                    "write_file",
                    r#"{"path":"b.rs","content":"second"}"#,
                ),
            ],
            "tool_calls",
        ),
        plain_text_round("stop", "unexpected continuation"),
    ];
    let mut manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(MockApiClient::new(replies))),
        files,
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let observe = async {
        let mut outputs = vec![];
        let mut approvals = 0;
        while let Some(update) = rx.recv().await {
            match update {
                ConversationStreamUpdate::ToolApprovalRequest(req) => {
                    approvals += 1;
                    req.response_tx.send(true).unwrap();
                }
                ConversationStreamUpdate::BlockStart {
                    block:
                        StreamBlock::ToolResult {
                            output, is_error, ..
                        },
                    ..
                } => outputs.push((output, is_error)),
                _ => {}
            }
        }
        (outputs, approvals)
    };
    let send = async {
        let result = manager
            .send_message("Write both files".into(), Some(&tx))
            .await;
        drop(tx);
        result
    };
    let (result, (outputs, approvals)) = tokio::join!(send, observe);
    release.send(())?;
    let turn = manager.file_tools.write().await;
    drop(turn);
    assert_eq!(outputs.len(), 2, "{outputs:?}");
    assert!(
        outputs[0].1 && outputs[0].0.contains("unknown"),
        "{outputs:?}"
    );
    assert!(
        outputs[1].1 && outputs[1].0.contains("skipped"),
        "{outputs:?}"
    );
    assert_eq!(approvals, 1);
    assert!(!dir.path().join("b.rs").exists());
    let error = result.unwrap_err();
    assert!(error.to_string().contains("unknown"), "{error}");
    Ok(())
}

fn manager(dir: &TempDir) -> ConversationManager {
    ConversationManager::new(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        ToolOperator::new(dir.path().into()),
    )
}

async fn blocked(manager: &ConversationManager, call: &CheckedCall) -> Result<()> {
    let held = manager.file_tools.write().await;
    let error = manager
        .execute_with_evidence(
            &mut Produced::default(),
            call,
            Duration::from_millis(150),
            None,
        )
        .await
        .unwrap_err();
    drop(held);
    assert!(error.to_string().contains("did not start"), "{error}");
    Ok(())
}

#[tokio::test]
async fn run_command_waits_for_the_write_turn() -> Result<()> {
    let dir = TempDir::new()?;
    let call = checked_read(
        "command",
        "run_command",
        json!({"command":"git","args":["--version"]}),
    )?;
    blocked(&manager(&dir), &call).await
}

#[tokio::test]
async fn mcp_waits_for_the_write_turn() -> Result<()> {
    let dir = TempDir::new()?;
    let name = "mcp.local.test";
    let call = CheckedCall::new(
        "remote",
        name,
        json!({}),
        crate::api::stream::text_normaliser::ArgumentSource::Json,
        crate::runtime::ToolPolicy::Full,
        &[json!({"name":name,"input_schema":{"type":"object"}})],
    )
    .map_err(anyhow::Error::msg)?;
    blocked(&manager(&dir), &call).await
}

#[cfg(unix)]
#[tokio::test]
async fn pre_tool_hook_waits_for_the_write_turn() -> Result<()> {
    let dir = TempDir::new()?;
    let marker = dir.path().join("started");
    let hook = HookConfig {
        trigger: HookTrigger::PreTool,
        tool: "read_file".to_owned(),
        command: "sh".to_owned(),
        args: vec![
            "-c".into(),
            "printf started > \"$1\"".into(),
            "hook".into(),
            marker.display().to_string(),
        ],
        on_fail: HookOnFail::Abort,
    };
    let manager = ConversationManager::new_with_hooks(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        ToolOperator::new(dir.path().into()),
        vec![hook],
    );
    let call = checked_read("hook", "read_file", json!({"path":"started"}))?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let approve = tokio::spawn(async move {
        while let Some(update) = rx.recv().await {
            if let ConversationStreamUpdate::ToolApprovalRequest(req) = update {
                req.response_tx.send(true).unwrap();
            }
        }
    });
    let held = manager.file_tools.write().await;
    let result = manager
        .execute_with_evidence(
            &mut Produced::default(),
            &call,
            Duration::from_millis(300),
            Some(&tx),
        )
        .await;
    assert!(!marker.exists(), "the hook ran beside a held write");
    assert!(result.unwrap_err().to_string().contains("did not start"));
    drop(held);
    manager
        .execute_with_evidence(
            &mut Produced::default(),
            &call,
            Duration::from_secs(5),
            Some(&tx),
        )
        .await?;
    drop(tx);
    approve.await?;
    assert_eq!(std::fs::read_to_string(marker)?, "started");
    Ok(())
}

#[test]
fn clearing_old_reads_keeps_unknown_writes() {
    let mut reader = Reader::new("a.rs", "old");
    reader
        .manager
        .tool_operator
        .uncertain_write(&json!({"path":"a.rs"}));
    reader.manager.forget_pages();
    assert!(reader.manager.tool_operator.needs_read("a.rs"));
}

#[test]
fn only_an_accepted_page_restores_the_read() {
    let mut reader = Reader::new("a.rs", "old");
    reader
        .manager
        .tool_operator
        .uncertain_write(&json!({"path":"a.rs"}));
    reader.ask(1);
    reader.read(1, 1);
    assert!(reader.manager.tool_operator.needs_read("a.rs"));
    reader.answered();
    assert!(!reader.manager.tool_operator.needs_read("a.rs"));
}
#[test]
fn final_approval_recheck_refuses_a_new_mark() -> Result<()> {
    let dir = TempDir::new()?;
    std::fs::write(dir.path().join("a.rs"), "original\nkeep\n")?;
    let mut op = ToolOperator::new(dir.path().into());
    let input = json!({"path":"a.rs","old_str":"original","new_str":"approved"});
    op.approved = op.approval_files("edit_file", &input)?;
    op.recheck_approval()?;
    op.uncertain_write(&input);
    let error = op.recheck_approval().expect_err("fresh read required");
    assert!(error.to_string().contains("read_file"), "{error}");
    Ok(())
}
