use crate::api::ApiClient;
use crate::config::Config;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn build_api_client_with_notes(config: &Config) -> Result<(ApiClient, Option<String>)> {
    let (notes_content, notes_warning) =
        resolve_notes_for_injection(config.notes_path.as_deref(), config.max_memory_tokens);
    let client = ApiClient::new(config)?.with_notes_content(notes_content);
    Ok((client, notes_warning))
}

pub fn resolve_notes_path_for_read(explicit_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = explicit_path {
        return Some(path.to_path_buf());
    }
    if let Some(root) = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        let path = PathBuf::from(root).join("vex").join("memory.md");
        if path.exists() {
            return Some(path);
        }
    }
    if let Some(home) = std::env::var("HOME").ok().filter(|value| !value.is_empty()) {
        let xdg_path = PathBuf::from(&home)
            .join(".config")
            .join("vex")
            .join("memory.md");
        if xdg_path.exists() {
            return Some(xdg_path);
        }
    }
    None
}

pub fn resolve_notes_path_for_write(explicit_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = explicit_path {
        return Some(path.to_path_buf());
    }
    if let Some(root) = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        return Some(PathBuf::from(root).join("vex").join("memory.md"));
    }
    if let Some(home) = std::env::var("HOME").ok().filter(|value| !value.is_empty()) {
        return Some(
            PathBuf::from(home)
                .join(".config")
                .join("vex")
                .join("memory.md"),
        );
    }
    None
}

pub fn clear_notes_file(explicit_path: Option<&Path>) -> std::io::Result<()> {
    let path = resolve_notes_path_for_read(explicit_path)
        .or_else(|| resolve_notes_path_for_write(explicit_path));
    if let Some(path) = path {
        let json_path = crate::runtime::memory_candidates::candidates_path(&path);
        if path.exists() || json_path.exists() {
            crate::runtime::memory_candidates::clear_store(&path)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
        }
    }
    Ok(())
}

pub fn resolve_notes_for_injection(
    explicit_path: Option<&Path>,
    token_budget: usize,
) -> (Option<String>, Option<String>) {
    let Some(path) = resolve_notes_path_for_read(explicit_path) else {
        return (None, None);
    };
    match crate::runtime::memory_candidates::load_or_migrate(&path) {
        Ok(store) => crate::runtime::memory_candidates::inject_accepted(&store, token_budget),
        Err(_) => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_notes_path_for_read_rejects_repo_local_fallback() {
        const PROBE: &str = "VEX_TEST_NOTES_REPO_LOCAL";
        if let Some(path) = std::env::var_os(PROBE) {
            let cwd = std::env::current_dir().unwrap();
            assert_eq!(cwd, PathBuf::from(path));
            assert!(cwd.join(".vex-memory.md").is_file());
            assert_eq!(resolve_notes_path_for_read(None), None);
            std::fs::write(cwd.join("checked"), "").unwrap();
            return;
        }

        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().canonicalize().unwrap();
        let home = cwd.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(cwd.join(".vex-memory.md"), "repo local note\n").unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(&cwd)
            .env(PROBE, &cwd)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env_remove("XDG_CONFIG_HOME")
            .args(["--exact", "session_notes::tests::test_resolve_notes_path_for_read_rejects_repo_local_fallback"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(cwd.join("checked").is_file(), "{result:?}");
    }

    #[test]
    fn test_resolve_notes_path_for_read_ignores_old_home_notes_path() {
        let _lock = crate::test_support::ENV_LOCK.blocking_lock();
        let old_home = std::env::var("HOME").ok();
        let old_xdg = std::env::var("XDG_CONFIG_HOME").ok();
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let old_notes_path = home.join(".vex").join("memory.md");
        std::fs::create_dir_all(old_notes_path.parent().unwrap()).unwrap();
        std::fs::write(&old_notes_path, "older note\n").unwrap();
        crate::test_support::test_set_var(&_lock, "HOME", &home);
        crate::test_support::test_remove_var(&_lock, "XDG_CONFIG_HOME");

        let resolved = resolve_notes_path_for_read(None);

        match old_home {
            Some(value) => crate::test_support::test_set_var(&_lock, "HOME", value),
            None => crate::test_support::test_remove_var(&_lock, "HOME"),
        }
        match old_xdg {
            Some(value) => crate::test_support::test_set_var(&_lock, "XDG_CONFIG_HOME", value),
            None => crate::test_support::test_remove_var(&_lock, "XDG_CONFIG_HOME"),
        }

        assert_eq!(resolved, None);
    }

    #[test]
    fn test_resolve_notes_for_injection_uses_passed_budget() {
        let temp = tempfile::tempdir().unwrap();
        let notes_path = temp.path().join("memory.md");
        std::fs::write(
            &notes_path,
            "a much longer notes body that exceeds a one-token budget under BPE counting",
        )
        .unwrap();

        let (content, warning) = resolve_notes_for_injection(Some(notes_path.as_path()), 1);

        assert!(content.is_none());
        assert!(
            warning
                .as_deref()
                .is_some_and(|message| message.contains("notes exceed token budget"))
        );
    }

    #[test]
    fn pending_auto_notes_are_not_injected_from_markdown() {
        let temp = tempfile::tempdir().unwrap();
        let notes_path = temp.path().join("memory.md");
        std::fs::write(
            &notes_path,
            "[42] [auto] extracted pending convention\noperator accepted fact\n",
        )
        .unwrap();

        let (content, warning) = resolve_notes_for_injection(Some(notes_path.as_path()), 4096);

        let content = content.expect("accepted user note should inject");
        assert!(content.contains("operator accepted fact"));
        assert!(!content.contains("extracted pending convention"));
        assert!(warning.is_none());
    }
}
