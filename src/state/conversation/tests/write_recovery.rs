use super::*;
use crate::state::conversation::{
    core::{CompletedToolCall, Produced},
    results::RoundResults,
};
use anyhow::{Context, bail};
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
    let failed = result.as_ref().err().map(ToString::to_string);
    let mut round = RoundResults::new(true, 2048);
    m.complete_call(
        CompletedToolCall::new("fresh", "read_file", &args, result, produced),
        &mut round,
        None,
    );
    let message = round.message();
    m.accept_results();
    if let Some(error) = failed {
        bail!(error);
    }
    let Content::Blocks(blocks) = message.content else {
        bail!("a result of the call")
    };
    let text = blocks.into_iter().find_map(|block| match block {
        ContentBlock::ToolResult { content, .. } => Some(content),
        _ => None,
    });
    text.context("a result of the call")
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

fn recovery_reader(dir: &TempDir, paged: bool) -> ConversationManager {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))).with_read_profile(
        crate::config::ReadProfile {
            targeted: paged,
            ..Default::default()
        },
    );
    client.set_server_info(crate::api::client::ServerInfo {
        n_ctx: 8192,
        ..Default::default()
    });
    assert_eq!(client.targeted_reads(), paged);
    ConversationManager::new(client, ToolOperator::new(dir.path().into()))
}

#[tokio::test]
async fn missing_file_read_restores_creation_after_unknown_write() -> Result<()> {
    for paged in [false, true] {
        let dir = TempDir::new()?;
        let mut m = recovery_reader(&dir, paged);
        m.tool_operator.uncertain_write(&json!({"path":"a.rs"}));
        let error = read(&mut m, json!({"path":"a.rs"})).await.unwrap_err();
        assert!(error.to_string().contains("Failed to read file"), "{error}");
        assert!(!m.tool_operator.needs_read("a.rs"), "paged={paged}");
        m.tool_operator.write_file("a.rs", "restored")?;
        assert_eq!(fs::read_to_string(dir.path().join("a.rs"))?, "restored");
    }
    Ok(())
}

#[tokio::test]
async fn empty_file_read_restores_writes_after_unknown_write() -> Result<()> {
    for paged in [false, true] {
        let dir = TempDir::new()?;
        fs::write(dir.path().join("a.rs"), "")?;
        let mut m = recovery_reader(&dir, paged);
        m.tool_operator.uncertain_write(&json!({"path":"a.rs"}));
        read(&mut m, json!({"path":"a.rs"})).await?;
        assert!(!m.tool_operator.needs_read("a.rs"), "paged={paged}");
    }
    Ok(())
}

#[tokio::test]
async fn failed_or_out_of_range_read_keeps_the_mark() -> Result<()> {
    for paged in [false, true] {
        let dir = TempDir::new()?;
        let file = dir.path().join("a.rs");
        let mut m = recovery_reader(&dir, paged);
        fs::write(&file, [0xff])?;
        m.tool_operator.uncertain_write(&json!({"path":"a.rs"}));
        assert!(read(&mut m, json!({"path":"a.rs"})).await.is_err());
        assert!(m.tool_operator.needs_read("a.rs"));
        fs::write(&file, "content")?;
        read(&mut m, json!({"path":"a.rs","offset":8})).await?;
        assert!(m.tool_operator.needs_read("a.rs"));
    }
    Ok(())
}

#[tokio::test]
async fn missing_source_recovers_only_after_the_late_move_ends() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("a.rs"), "old")?;
    let mut m = manager(&dir);
    let (release, resume) = std::sync::mpsc::channel();
    let resume = std::sync::Mutex::new(resume);
    m.tool_operator.after_claim = Some(Arc::new(move || {
        let _ = resume.lock().unwrap().recv_timeout(Duration::from_secs(8));
    }));
    let args = json!({"old_path":"a.rs","new_path":"b.rs"});
    let approved = m.tool_operator.approval_files("rename_file", &args)?;
    let call = checked_read("move", "rename_file", args)?;
    let wait = Duration::from_millis(250);
    let error = m
        .execute_approved(&mut Produced::default(), &call, wait, None, approved)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("unknown"), "{error}");
    let input = json!({"path":"a.rs"});
    let blocked = checked_read("blocked", "read_file", input.clone())?;
    let mut produced = Produced::default();
    let error = m
        .execute_with_evidence(&mut produced, &blocked, wait, None)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("did not start"), "{error}");
    m.complete_call(
        CompletedToolCall::new("blocked", "read_file", &input, Err(error), produced),
        &mut RoundResults::new(true, 2048),
        None,
    );
    assert!(m.tool_operator.needs_read("a.rs"));
    release.send(())?;
    assert!(read(&mut m, input).await.is_err());
    assert_eq!(fs::read_to_string(dir.path().join("b.rs"))?, "old");
    assert!(!m.tool_operator.needs_read("a.rs"));
    assert!(m.tool_operator.needs_read("b.rs"));
    Ok(())
}

#[tokio::test]
async fn unknown_folder_move_protects_both_trees_until_each_path_is_checked() -> Result<()> {
    let dir = TempDir::new()?;
    fs::create_dir_all(dir.path().join("src/nested"))?;
    for path in ["src/a.rs", "src/nested/b.rs"] {
        fs::write(dir.path().join(path), "old\nkeep\n")?;
    }
    let mut m = manager(&dir);
    let input = json!({"old_path":"src","new_path":"lib"});
    m.tool_operator.uncertain_write(&input);
    fs::rename(dir.path().join("src"), dir.path().join("lib"))?;
    fs::create_dir(dir.path().join("src"))?;
    fs::write(dir.path().join("src/a.rs"), "old\nkeep\n")?;
    for path in ["src/a.rs", "lib/a.rs", "lib/nested/b.rs"] {
        let refusal = m.tool_operator.edit_file(path, "old", "new").unwrap_err();
        assert!(refusal.to_string().contains("read_file"), "{refusal}");
    }
    assert!(!m.tool_operator.needs_read("library/a.rs"));
    for folder in ["src", "lib"] {
        assert!(m.tool_operator.needs_read(folder));
        let list = checked_read("list", "list_files", json!({"path":folder}))?;
        m.execute_with_evidence(
            &mut Produced::default(),
            &list,
            Duration::from_secs(3),
            None,
        )
        .await?;
        m.accept_results();
        assert!(!m.tool_operator.needs_read(folder));
        let path = format!("{folder}/a.rs");
        assert!(m.tool_operator.needs_read(&path));
        read(&mut m, json!({"path":path})).await?;
        m.tool_operator.edit_file(&path, "old", "new")?;
        assert!(m.tool_operator.needs_read("lib/nested/b.rs"));
    }
    m.tool_operator.uncertain_write(&input);
    assert!(m.tool_operator.needs_read("lib/a.rs"));
    Ok(())
}
