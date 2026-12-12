use super::*;
use std::io::Write;
use tempfile::TempDir;

fn write_config(dir: &TempDir, name: &str, content: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    let mut f = std::fs::File::create(&path).expect("create config file");
    f.write_all(content.as_bytes()).expect("write");
    path
}

#[test]
fn test_search_config_loads_from_both_layers() {
    let dir = tempfile::tempdir().expect("tempdir");

    let user_cfg = write_config(
        &dir,
        "user.toml",
        r#"
[search]
enabled = false
exclude = ["src/vendor/"]
"#,
    );

    let vex_dir = dir.path().join(".vex");
    std::fs::create_dir_all(&vex_dir).expect("mkdir .vex");
    let repo_cfg = vex_dir.join("config.toml");
    std::fs::write(
        &repo_cfg,
        r#"
[search]
enabled = true
"#,
    )
    .expect("write repo config");

    let config = load_for_tests(dir.path(), Some(&user_cfg), None).expect("load_for_tests failed");

    assert!(
        config.search.enabled,
        "repo layer must override user layer for [search].enabled"
    );

    assert!(
        config.search.exclude.contains(&"src/vendor/".to_string()),
        "user layer exclude list must be visible when repo layer omits it"
    );
}

#[test]
fn search_exclude_entries_are_normalized_with_trailing_slash() {
    let dir = tempfile::tempdir().expect("tempdir");
    let user_cfg = write_config(
        &dir,
        "user.toml",
        r#"
[search]
exclude = ["src", "vendor", "build/"]
"#,
    );

    let config = load_for_tests(dir.path(), Some(&user_cfg), None).expect("load_for_tests failed");

    assert!(
        config.search.exclude.contains(&"src/".to_string()),
        "exclude entry without trailing slash must be normalized"
    );
    assert!(
        config.search.exclude.contains(&"vendor/".to_string()),
        "exclude entry without trailing slash must be normalized"
    );
    assert!(
        config.search.exclude.contains(&"build/".to_string()),
        "exclude entry with trailing slash must remain unchanged"
    );
}

#[test]
fn sandbox_selectors_match_the_configured_drivers() {
    use crate::runtime::SandboxKind;
    for kind in [
        SandboxKind::Passthrough,
        SandboxKind::MacosExec,
        SandboxKind::Container,
        SandboxKind::Bubblewrap,
    ] {
        assert_eq!(parse_sandbox_kind(kind.as_str().to_owned()), Some(kind));
    }
    for unsupported in ["pledge", "seccomp"] {
        assert_eq!(parse_sandbox_kind(unsupported.to_owned()), None);
    }
}

#[test]
fn hook_failure_policy_accepts_abort_and_rejects_block() {
    use crate::config::{HookOnFail, default_hook_on_fail};
    assert_eq!(default_hook_on_fail(), HookOnFail::Warn);
    for (name, expected) in [
        ("warn", HookOnFail::Warn),
        ("abort", HookOnFail::Abort),
        ("ignore", HookOnFail::Ignore),
    ] {
        assert_eq!(
            serde_json::from_value::<HookOnFail>(serde_json::json!(name)).unwrap(),
            expected
        );
    }
    assert!(serde_json::from_value::<HookOnFail>(serde_json::json!("block")).is_err());
}
