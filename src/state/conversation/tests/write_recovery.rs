use super::*;
use crate::state::conversation::{
    core::{CompletedToolCall, Produced},
    results::RoundResults,
};
use std::fs;

fn manager(dir: &TempDir) -> ConversationManager {
    ConversationManager::new(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        ToolOperator::new(dir.path().into()),
    )
}

async fn read(m: &mut ConversationManager, args: serde_json::Value) -> Result<String> {
    let call = checked_read("fresh", "read_file", args.clone())?;
    let mut produced = Produced::default();
    let result = m
        .execute_with_evidence(&mut produced, &call, Duration::from_secs(3), None)
        .await;
    let text = result.as_ref().cloned().map_err(|e| anyhow::anyhow!("{e}"));
    m.complete_call(
        CompletedToolCall::new("fresh", "read_file", &args, result, produced),
        &mut RoundResults::new(true, 2048),
        None,
    );
    m.accept_results();
    text
}

async fn aliases(dir: &TempDir, alias: &str) -> Result<()> {
    for (name, input) in [
        (
            "edit_file",
            json!({"path":"a.rs","old_str":"old","new_str":"new"}),
        ),
        ("write_file", json!({"path":"a.rs","content":"new"})),
        ("apply_patch", json!({"path":"a.rs","content":"new"})),
        ("rename_file", json!({"old_path":"a.rs","new_path":"b.rs"})),
        ("rename_file", json!({"old_path":"b.rs","new_path":"a.rs"})),
    ] {
        for fresh in [alias, "a.rs"] {
            let mut m = manager(dir);
            m.tool_operator.uncertain_write(&json!({"path":alias}));
            let error = m
                .tool_operator
                .approval_files(name, &input)
                .expect_err(name);
            assert!(error.to_string().contains("read_file"), "{name}: {error}");
            let call = checked_read("refused", name, input.clone())?;
            let refused = m
                .execute_with_evidence(
                    &mut Produced::default(),
                    &call,
                    Duration::from_secs(3),
                    None,
                )
                .await
                .expect_err(name);
            assert!(
                refused.to_string().contains("read_file"),
                "{name}: {refused}"
            );
            assert!(read(&mut m, json!({"path":fresh})).await?.contains("old"));
            m.tool_operator.approval_files(name, &input)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn unknown_write_follows_the_file_through_a_link() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("a.rs"), "old")?;
    fs::write(dir.path().join("b.rs"), "other")?;
    std::os::unix::fs::symlink("a.rs", dir.path().join("link.rs"))?;
    aliases(&dir, "link.rs").await
}

#[tokio::test]
async fn unknown_write_follows_the_file_on_case_insensitive_volumes() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("a.rs"), "old")?;
    fs::write(dir.path().join("b.rs"), "other")?;
    if dir.path().join("A.RS").exists() {
        aliases(&dir, "A.RS").await?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn unknown_new_file_uses_the_real_folder() -> Result<()> {
    let dir = TempDir::new()?;
    fs::create_dir(dir.path().join("src"))?;
    std::os::unix::fs::symlink("src", dir.path().join("view"))?;
    let m = manager(&dir);
    m.tool_operator
        .uncertain_write(&json!({"old_path":"view/a.rs","new_path":"view/b.rs"}));
    for name in ["src/a.rs", "src/b.rs"] {
        assert!(m.tool_operator.needs_read(name), "{name}");
    }
    Ok(())
}
