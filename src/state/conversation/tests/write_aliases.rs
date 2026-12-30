use super::*;
use std::fs;

#[test]
fn uncertain_missing_name_keeps_its_case_rule_after_creation_and_move() -> Result<()> {
    let dir = TempDir::new()?;
    let base = dir.path();
    fs::write(base.join("Upper.rs"), "first")?;
    let insensitive = base.join("upper.rs").exists();
    let op = ToolOperator::new(base.to_owned());
    op.uncertain_write(&json!({"path":"new.rs"}));
    assert_eq!(op.needs_read("NEW.RS"), insensitive, "before creation");
    fs::write(base.join("new.rs"), "late")?;
    assert_eq!(op.needs_read("NEW.RS"), insensitive, "after creation");
    op.read_again("NEW.RS");
    assert_ne!(op.needs_read("new.rs"), insensitive);
    op.uncertain_write(&json!({"old_path":"Upper.rs","new_path":"moved.rs"}));
    fs::rename(base.join("Upper.rs"), base.join("moved.rs"))?;
    assert_eq!(op.needs_read("upper.rs"), insensitive, "after move");
    if insensitive {
        assert!(op.write_file("upper.rs", "second").is_err());
    }
    op.read_again("upper.rs");
    assert_ne!(op.needs_read("Upper.rs"), insensitive);
    assert!(op.needs_read("moved.rs"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn unknown_write_uses_the_missing_destination_of_a_link() -> Result<()> {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new()?;
    let root = dir.path();
    symlink("a.rs", root.join("link.rs"))?;
    symlink("link.rs", root.join("again.rs"))?;
    let op = ToolOperator::new(root.into());
    op.uncertain_write(&json!({"path":"again.rs"}));
    assert!(op.needs_read("a.rs"));
    fs::write(root.join("a.rs"), "old\nkeep\n")?;
    let refusal = op.edit_file("a.rs", "old", "new").unwrap_err();
    assert!(refusal.to_string().contains("read_file"));
    op.read_again("link.rs");
    assert!(!op.needs_read("a.rs"));
    op.uncertain_write(&json!({"old_path":"a.rs","new_path":"b.rs"}));
    fs::rename(root.join("a.rs"), root.join("b.rs"))?;
    assert!(op.needs_read("link.rs"));
    assert!(op.write_file("link.rs", "more").is_err());
    op.read_again("again.rs");
    assert!(!op.needs_read("a.rs"));
    assert!(op.needs_read("b.rs"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn missing_link_destination_must_stay_in_the_workspace() -> Result<()> {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new()?;
    let outside = TempDir::new()?;
    symlink(outside.path().join("absent.rs"), dir.path().join("link.rs"))?;
    let op = ToolOperator::new(dir.path().into());
    assert!(op.write_keys(&json!({"path":"link.rs"})).is_err());
    assert!(!outside.path().join("absent.rs").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn workspace_guard_refuses_a_link_to_an_absent_external_file() -> Result<()> {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new()?;
    let outside = TempDir::new()?;
    let external = outside.path().join("absent.rs");
    let link = dir.path().join("link.rs");
    symlink(&external, &link)?;
    symlink("link.rs", dir.path().join("again.rs"))?;
    let op = ToolOperator::new(dir.path().into());
    assert!(op.write_file("again.rs", "new").is_err());
    assert!(!external.exists());
    Ok(())
}

#[tokio::test]
async fn cancelled_or_unaccepted_reads_keep_the_mark() -> Result<()> {
    use crate::state::conversation::{
        core::{CompletedToolCall, Produced},
        results::RoundResults,
    };
    for paged in [false, true] {
        for content in [None, Some(""), Some("old\nkeep\n")] {
            for cancel in [false, true] {
                let dir = TempDir::new()?;
                if let Some(text) = content {
                    fs::write(dir.path().join("a.rs"), text)?;
                }
                let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])))
                    .with_read_profile(crate::config::ReadProfile {
                        targeted: paged,
                        ..Default::default()
                    });
                client.set_server_info(crate::api::client::ServerInfo {
                    n_ctx: 8192,
                    ..Default::default()
                });
                let mut m = ConversationManager::new(client, ToolOperator::new(dir.path().into()));
                let input = json!({"path":"a.rs"});
                m.tool_operator.uncertain_write(&input);
                let call = checked_read("fresh", "read_file", input.clone())?;
                let mut produced = Produced::default();
                let result = m
                    .execute_with_evidence(&mut produced, &call, Duration::from_secs(3), None)
                    .await;
                assert_eq!(result.is_ok(), content.is_some());
                if cancel {
                    m.cancel.cancel();
                }
                m.complete_call(
                    CompletedToolCall::new("fresh", "read_file", &input, result, produced),
                    &mut RoundResults::new(true, 2048),
                    None,
                );
                assert!(
                    m.tool_operator.needs_read("a.rs"),
                    "before acceptance: {content:?} paged={paged}"
                );
                if !cancel {
                    m.tool_operator.reads().drop_offered();
                }
                m.accept_results();
                assert!(
                    m.tool_operator.needs_read("a.rs"),
                    "cancel={cancel} paged={paged} {content:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn both_history_cuts_and_clear_messages_preserve_unknown_writes() {
    let mut reader = super::reading::Reader::new("a.rs", "old\nkeep\n");
    reader.ask(1);
    reader.read(1, 1);
    reader.answered();
    reader
        .manager
        .tool_operator
        .uncertain_write(&json!({"path":"a.rs"}));
    for (role, content) in [
        ("assistant", "word ".repeat(30_000)),
        ("user", "tool_result other:\nresult".to_string()),
    ] {
        reader.manager.api_messages.push(ApiMessage {
            role: role.into(),
            content: Content::Text(content),
            cache_hint: None,
        });
    }
    reader.read(2, 1);
    let admitted = reader.manager.admit_request(0, 0).unwrap();
    assert!(admitted.cut.is_some());
    assert!(reader.manager.tool_operator.needs_read("a.rs"));
    reader.manager.clear_messages();
    assert!(reader.manager.tool_operator.needs_read("a.rs"));
}
