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
