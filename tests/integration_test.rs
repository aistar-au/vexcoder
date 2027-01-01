use reqwest::header::HeaderMap;
use vexcoder::batch_mode::{AutoApproveScope, BatchRunOpts, OutputFormat, build_batch_runtime};
use vexcoder::config::Config;
use vexcoder::runtime::{ModelBackendKind, ModelProtocol, ToolCallMode, ToolPolicy};
use vexcoder::types::ModelProfile;

mod test_support {
    pub struct EnvLock(tokio::sync::Mutex<()>);
    impl EnvLock {
        pub const fn new() -> Self {
            Self(tokio::sync::Mutex::const_new(()))
        }
        pub fn blocking_lock(&self) -> EnvLockGuard<'_> {
            EnvLockGuard {
                _guard: self.0.blocking_lock(),
            }
        }
        pub async fn lock(&self) -> EnvLockGuard<'_> {
            EnvLockGuard {
                _guard: self.0.lock().await,
            }
        }
    }
    pub struct EnvLockGuard<'a> {
        _guard: tokio::sync::MutexGuard<'a, ()>,
    }
    impl EnvLockGuard<'_> {
        #[allow(unsafe_code)]
        pub fn set_var(&self, key: &str, val: impl AsRef<std::ffi::OsStr>) {
            unsafe { std::env::set_var(key, val) }
        }
        #[allow(unsafe_code)]
        pub fn remove_var(&self, key: &str) {
            unsafe { std::env::remove_var(key) }
        }
    }
    pub static ENV_LOCK: EnvLock = EnvLock::new();
}

fn make_local_config(temp: &std::path::Path) -> Config {
    Config {
        model_token: None,
        model_name: "local/test-model".to_string(),
        model_url: "http://localhost:8080/v1/messages".to_string(),
        model_url_skip_tls_check: false,
        working_dir: temp.to_path_buf(),
        model_backend: ModelBackendKind::LocalRuntime,
        model_protocol: ModelProtocol::MessagesV1,
        tool_call_mode: ToolCallMode::Structured,
        tool_policy: ToolPolicy::Full,
        model_profile: ModelProfile::default_for_backend(ModelBackendKind::LocalRuntime),
        max_project_instructions_tokens: 4096,
        max_memory_tokens: 2048,
        sandbox: vexcoder::runtime::SandboxConfig::default(),
        model_headers: HeaderMap::new(),
        mcp_servers: Vec::new(),
        http_hooks: Vec::new(),
        compaction: vexcoder::config::CompactionConfig::default(),
        undo: vexcoder::config::UndoConfig::default(),
        search: vexcoder::config::SearchConfig::default(),
        notes_path: None,
        api: vexcoder::config::ApiConfig::default(),
        hooks: Vec::new(),
        auto_memory: vexcoder::config::AutoMemoryConfig::default(),
        api_client: vexcoder::config::ApiClientConfig::default(),
        force: false,
        bypass_policy: false,
        expand_context: false,
    }
}

#[test]
fn config_validation_rejects_remote_endpoint_and_allows_local() {
    let temp = tempfile::tempdir().unwrap();
    let mut remote = make_local_config(temp.path());
    remote.model_token = Some("test-key".to_string());
    remote.model_url = "https://model.example.internal/v1/messages".to_string();
    remote.model_backend = ModelBackendKind::ApiServer;
    assert!(
        remote.validate().is_err(),
        "remote model without https must be rejected"
    );

    assert!(
        make_local_config(temp.path()).validate().is_ok(),
        "local endpoint must be allowed"
    );
}

#[test]
fn config_layering_env_wins_over_repo_and_user_wins_over_system() {
    let _lock = crate::test_support::ENV_LOCK.blocking_lock();
    _lock.remove_var("VEX_MODEL_NAME");
    _lock.remove_var("VEX_MODEL_URL");
    let temp = tempfile::tempdir().unwrap();
    let repo_root = temp.path().join("repo");
    let cwd = repo_root.join("sub");
    std::fs::create_dir_all(repo_root.join(".vex")).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::write(
        repo_root.join(".vex/config.toml"),
        "model_name = \"repo-model\"\nmodel_url = \"http://repo.example/v1\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join("user.toml"),
        "model_name = \"user-model\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join("system.toml"),
        "model_name = \"system-model\"\n",
    )
    .unwrap();

    _lock.set_var("VEX_MODEL_NAME", "env-model");
    let cfg = Config::load_for_tests(
        &cwd,
        Some(&temp.path().join("user.toml")),
        Some(&temp.path().join("system.toml")),
    )
    .unwrap();
    assert_eq!(cfg.model_name, "env-model", "env must win");
    assert_eq!(
        cfg.model_url, "http://repo.example/v1",
        "repo must supply url"
    );
    _lock.remove_var("VEX_MODEL_NAME");

    let cfg2 = Config::load_for_tests(
        &cwd,
        Some(&temp.path().join("user.toml")),
        Some(&temp.path().join("system.toml")),
    )
    .unwrap();
    assert_eq!(cfg2.model_name, "repo-model", "repo must win over user");
    _lock.remove_var("VEX_MODEL_NAME");
    _lock.remove_var("VEX_MODEL_URL");
}

#[test]
fn config_rejects_security_sensitive_and_unknown_keys_in_any_layer() {
    let _lock = crate::test_support::ENV_LOCK.blocking_lock();
    let temp = tempfile::tempdir().unwrap();
    let cwd = temp.path().join("project");
    std::fs::create_dir_all(&cwd).unwrap();

    let cases = [
        (
            "model_token.toml",
            "model_token = \"secret\"\n",
            "model_token",
        ),
        (
            "unknown.toml",
            "model_name = \"ok\"\nunknown_key = \"bad\"\n",
            "unknown_key",
        ),
    ];
    for (filename, content, expected_in_err) in &cases {
        let user_cfg = temp.path().join(filename);
        std::fs::write(&user_cfg, content).unwrap();
        let err = Config::load_for_tests(&cwd, Some(&user_cfg), None).unwrap_err();
        assert!(
            format!("{err:#}").contains(expected_in_err),
            "{filename}: unexpected error: {err:#}"
        );
    }

    let repo_root = temp.path().join("repo");
    let repo_cwd = repo_root.join("sub");
    std::fs::create_dir_all(repo_root.join(".vex")).unwrap();
    std::fs::create_dir_all(&repo_cwd).unwrap();
    for (content, key) in [
        ("notes_path = \"/tmp/notes.md\"\n", "notes_path"),
        (
            "[[hooks]]\nevent = \"post_tool\"\ntool = \"write_file\"\ncommand = \"echo\"\nargs = []\non_fail = \"warn\"\n",
            "hooks",
        ),
    ] {
        std::fs::write(repo_root.join(".vex/config.toml"), content).unwrap();
        let err = Config::load_for_tests(&repo_cwd, None, None).unwrap_err();
        assert!(
            format!("{err:#}").contains(key),
            "{key}: unexpected error: {err:#}"
        );
    }
}

#[tokio::test]
async fn batch_runtime_builds_successfully_with_correct_default_opts() {
    let _lock = crate::test_support::ENV_LOCK.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let opts = BatchRunOpts::default();
    assert!(matches!(opts.format, OutputFormat::Jsonl));
    assert!(opts.max_turns.is_none() && opts.auto_approve.is_none());
    assert_ne!(
        format!("{:?}", AutoApproveScope::Once),
        format!("{:?}", AutoApproveScope::Task)
    );

    let result = build_batch_runtime(
        &make_local_config(temp.path()),
        "test task".to_string(),
        BatchRunOpts::default(),
    );
    assert!(
        result.is_ok(),
        "build_batch_runtime must succeed without a running server: {:?}",
        result.err()
    );
}
