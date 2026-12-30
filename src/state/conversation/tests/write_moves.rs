use super::*;
use crate::state::conversation::{
    core::{CompletedToolCall, Produced},
    results::RoundResults,
};
use std::fs;

#[cfg(unix)]
async fn late_link(name: &str, input: serde_json::Value, expected: Option<&str>) -> Result<()> {
    let dir = TempDir::new()?;
    let root = dir.path();
    fs::write(root.join("a.rs"), "original\nkeep\n")?;
    fs::write(root.join("b.rs"), "moved\nkeep\n")?;
    std::os::unix::fs::symlink("a.rs", root.join("link.rs"))?;
    let mut m = manager(&dir);
    let (release, resume) = std::sync::mpsc::channel();
    let resume = std::sync::Mutex::new(resume);
    m.tool_operator.after_claim = Some(Arc::new(move || {
        let _ = resume.lock().unwrap().recv_timeout(Duration::from_secs(8));
    }));
    let files = m.tool_operator.approval_files(name, &input)?;
    let call = checked_read("late", name, input)?;
    let error = m
        .execute_approved(
            &mut Produced::default(),
            &call,
            Duration::from_millis(250),
            None,
            files,
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("unknown"), "{error}");
    release.send(())?;
    drop(m.file_tools.write().await);
    let op = &m.tool_operator;
    assert!(op.needs_read("a.rs"));
    let link = root.join("link.rs");
    if let Some(text) = expected {
        assert_eq!(fs::read_to_string(&link)?, text);
        assert!(!link.is_symlink());
        let error = op.edit_file("link.rs", "keep", "other").unwrap_err();
        assert!(error.to_string().contains("read_file"), "{error}");
        assert_eq!(fs::read_to_string(&link)?, text);
    } else {
        assert!(root.join("c.rs").is_symlink());
        assert!(op.write_file("link.rs", "other").is_err());
        assert!(!link.exists());
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn late_patch_protects_the_replaced_link() -> Result<()> {
    late_link(
        "apply_patch",
        json!({"path":"link.rs","content":"patched\nkeep\n"}),
        Some("patched\nkeep\n"),
    )
    .await
}

#[cfg(unix)]
#[tokio::test]
async fn late_move_protects_the_replaced_link() -> Result<()> {
    late_link(
        "rename_file",
        json!({"old_path":"b.rs","new_path":"link.rs"}),
        Some("moved\nkeep\n"),
    )
    .await
}

#[cfg(unix)]
#[tokio::test]
async fn late_move_protects_the_vacated_link() -> Result<()> {
    late_link(
        "rename_file",
        json!({"old_path":"link.rs","new_path":"c.rs"}),
        None,
    )
    .await
}

fn manager(dir: &TempDir) -> ConversationManager {
    ConversationManager::new(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        ToolOperator::new(dir.path().into()),
    )
}

fn protect_directory(marked: &str) -> Result<()> {
    let dir = TempDir::new()?;
    fs::create_dir(dir.path().join("src"))?;
    fs::write(dir.path().join("src/a.rs"), "old")?;
    let op = manager(&dir).tool_operator;
    op.uncertain_write(&json!({"path":marked}));
    let error = op.rename_file("src", "third").unwrap_err().to_string();
    assert!(
        error.contains(marked) && error.contains("read_file"),
        "{error}"
    );
    assert!(dir.path().join("src/a.rs").exists());
    assert!(!dir.path().join("third").exists());
    let both = json!({"old_path":"src","new_path":"third"});
    assert!(op.approval_files("rename_file", &both).is_err());
    op.read_again(marked);
    op.rename_file("src", "third")?;
    assert!(dir.path().join("third/a.rs").exists());
    Ok(())
}

#[test]
fn move_requires_a_read_under_the_source() -> Result<()> {
    protect_directory("src/a.rs")
}

#[test]
fn move_requires_a_read_under_the_destination() -> Result<()> {
    protect_directory("third/a.rs")
}

#[tokio::test]
async fn a_directory_listing_counts_only_after_an_answer() -> Result<()> {
    let dir = TempDir::new()?;
    fs::create_dir(dir.path().join("src"))?;
    let mut m = manager(&dir);
    m.tool_operator
        .uncertain_write(&json!({"old_path":"src","new_path":"lib"}));
    let input = json!({"path":"src"});
    let call = checked_read("list", "list_files", input.clone())?;
    let mut produced = Produced::default();
    let text = m
        .execute_with_evidence(&mut produced, &call, Duration::from_secs(3), None)
        .await?;
    let mut round = RoundResults::new(true, 2048);
    m.complete_call(
        CompletedToolCall::new("list", "list_files", &input, Ok(text), produced),
        &mut round,
        None,
    );
    m.api_messages.push(round.message());
    assert!(m.tool_operator.rename_file("src", "third").is_err());
    assert!(dir.path().join("src").exists());
    m.accept_results();
    m.tool_operator.rename_file("src", "third")?;
    assert!(dir.path().join("third").exists());
    Ok(())
}
