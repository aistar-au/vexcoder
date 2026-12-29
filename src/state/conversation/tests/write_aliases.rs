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
