use crate::app::task_facade::{
    facade_delegate_session_task, facade_get_session_task, facade_release_session_task,
    facade_update_session_task_status,
};
use crate::runtime::{SessionTaskStatus, WorktreeLeaseManager};

struct Fixture {
    repo: tempfile::TempDir,
    manager: WorktreeLeaseManager,
}
impl Fixture {
    fn new() -> Self {
        let repo = tempfile::tempdir().unwrap();
        crate::test_support::git::init_repo(repo.path());
        let manager = WorktreeLeaseManager::new(
            repo.path(),
            crate::runtime::TaskState::state_dir_from(repo.path()),
        );
        Self { repo, manager }
    }
    fn metadata_path(&self, id: &str) -> std::path::PathBuf {
        crate::runtime::TaskState::state_dir_from(self.repo.path())
            .join("worktree-leases")
            .join(format!("{id}.json"))
    }
}

#[test]
fn replacing_an_active_lease_never_authorizes_a_session_transition() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let id = delegate(&f);
    let path = f.metadata_path(&id);
    let mut lease = f.manager.load(&id).unwrap();
    lease.acquired_at += 1;
    std::fs::write(path, serde_json::to_vec(&lease).unwrap()).unwrap();
    assert_eq!(f.manager.load(&id).unwrap(), lease);
    assert!(facade_update_session_task_status(f.repo.path(), &id, "running").is_err());
    assert!(facade_release_session_task(f.repo.path(), &id).is_err());
    assert!(lease.path.exists());
}

#[test]
fn two_pending_tasks_keep_distinct_folders_and_cannot_be_claimed_twice() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let root = f.repo.path();
    let ids = [delegate(&f), delegate(&f)];
    let tasks = ids.map(|id| {
        let task = crate::app::task_facade::launch::claim(root, &id).unwrap();
        assert_eq!(task.worktree_path, Some(f.manager.load(&id).unwrap().path));
        assert!(crate::app::task_facade::launch::claim(root, &id).is_err());
        assert!(facade_release_session_task(root, &id).is_err());
        assert!(facade_update_session_task_status(root, &id, "completed").is_err());
        assert_eq!(
            facade_get_session_task(root, &id)
                .unwrap()
                .unwrap()
                .lifecycle_state,
            SessionTaskStatus::Running.to_string()
        );
        assert_eq!(task.original_lease, Some(f.manager.load(&id).unwrap()));
        task
    });
    assert_ne!(tasks[0].worktree_path, tasks[1].worktree_path);
}

#[tokio::test]
async fn two_tasks_load_instructions_only_from_their_leased_folders() {
    use crate::test_support::{RequestLog, spawn_axum_server};
    use axum::{Json, Router, routing::post};
    use serde_json::{Value, json};

    let _guard = crate::test_support::ENV_LOCK.lock().await;
    let f = Fixture::new();
    let requests = RequestLog::default();
    let log = requests.clone();
    let route = post(move |Json(body): Json<Value>| {
        log.lock().unwrap().push(body);
        async {
            let frames = [
                json!({"choices":[{"index":0,"delta":{"content":"ok"},"finish_reason":null}]}),
                json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}),
            ];
            let data = format!("data: {}\n\ndata: {}\n\n", frames[0], frames[1]);
            ([("content-type", "text/event-stream")], data)
        }
    });
    let (server, addr) =
        spawn_axum_server(Router::new().route("/v1/chat/completions", route)).await;
    let mut cfg = crate::config::Config::default_for_tui();
    cfg.working_dir = f.repo.path().to_owned();
    cfg.model_protocol = crate::runtime::ModelProtocol::ChatCompat;
    cfg.model_url = format!("http://{addr}/v1/chat/completions");
    let read = || {
        assign(
            &f,
            "[task]\nintent='read_only'\ninstruction='Inspect the workspace.'",
        )
    };
    let ids = [read(), read()];
    for (i, id) in ids.iter().enumerate() {
        let lease = f.manager.load(id).unwrap();
        let marker = format!("Use the task glossary {i}.");
        std::fs::write(lease.path.join("AGENTS.md"), &marker).unwrap();
        let run = crate::app::run_delegated_task(&cfg, id).await.unwrap();
        assert_eq!(run.task_id, *id);
        assert_eq!(
            run.status,
            crate::runtime::TaskStatus::FinishedUnverified,
            "{:?}",
            run.output_lines
        );
        let body = requests.lock().unwrap().last().unwrap().to_string();
        assert!(body.contains(&marker));
        assert!(!body.contains(&format!("Use the task glossary {}.", 1 - i)));
        assert!(!cfg.working_dir.join("AGENTS.md").exists());
        assert!(crate::app::run_delegated_task(&cfg, id).await.is_err());
        assert!(facade_release_session_task(&cfg.working_dir, id).is_err());
        assert!(lease.path.exists());
    }
    server.abort();
}

fn session(
    f: &Fixture,
) -> (
    crate::app::TuiMode,
    crate::runtime::WorktreeLease,
    crate::runtime::WorktreeLease,
) {
    let own = f.manager.load(&delegate(f)).unwrap();
    let other = f.manager.load(&delegate(f)).unwrap();
    let mut config = crate::config::Config::default_for_tui();
    config.working_dir = own.path.clone();
    (
        crate::app::TuiMode::new_with_config(None, config),
        own,
        other,
    )
}

#[test]
fn validation_keeps_the_lease_that_started_the_session() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let (mut mode, mut own, _) = session(&f);
    let before = crate::git::started(&own.path);
    own.acquired_at += 1;
    std::fs::write(
        f.metadata_path(&own.task_id),
        serde_json::to_vec(&own).unwrap(),
    )
    .unwrap();
    mode.handle_run_command("git status");
    let history = mode.history_lines().join("\n");
    assert!(history.contains("lease"), "{history}");
    assert_eq!(crate::git::started(&own.path), before);
}

#[test]
fn delegated_initialization_preserves_the_worktree_and_external_files() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let (mut mode, own, other) = session(&f);
    #[cfg(unix)]
    std::os::unix::fs::symlink(other.path.clone(), own.path.join(".vex")).unwrap();
    mode.handle_init_command("");
    assert!(!other.path.join("config.toml").exists());
    assert!(!own.path.join("AGENTS.md").exists());
    assert!(!own.path.join(".vex/config.toml").exists());
}

#[test]
fn delegated_undo_does_not_consume_or_apply_a_checkpoint() {
    use crate::api::{ApiClient, mock_client::MockApiClient};
    use crate::state::{ConversationManager, UndoCheckpoint};

    use crate::tools::ToolOperator;
    use std::sync::Arc;

    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let (mut mode, own, other) = session(&f);
    let target = other.path.join("tracked.txt");
    let cleanup = own.path.join("tracked.txt");
    let saved = std::fs::read(&target).unwrap();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(Vec::new())));
    let mut conversation = ConversationManager::new(client, ToolOperator::new(own.path.clone()))
        .with_undo_enabled(true);
    conversation.push_undo_checkpoint(UndoCheckpoint {
        tool_name: "edit_file".into(),
        path: target.clone(),
        cleanup_path: Some(cleanup.clone()),
        previous_content: Some(b"restored".to_vec()),
    });
    let (tx, _updates) = crate::runtime::inbox::channel();
    let ctx = crate::runtime::context::RuntimeContext::new(
        conversation,
        tx,
        tokio_util::sync::CancellationToken::new(),
    );
    assert_eq!(ctx.undo_stack_len(), 1);
    mode.handle_undo_command(&ctx);
    assert_eq!(ctx.undo_stack_len(), 1);
    assert_eq!(std::fs::read(target).unwrap(), saved);
    assert_eq!(std::fs::read(cleanup).unwrap(), saved);
}

fn delegate(f: &Fixture) -> String {
    assign(f, "inspect workspace")
}

fn assign(f: &Fixture, prompt: &str) -> String {
    std::fs::create_dir_all(f.repo.path().join(".vex")).unwrap();
    std::fs::write(
        f.repo.path().join(".vex/agents.toml"),
        "[[agents]]\nname = \"worker\"\nisolation = \"worktree\"\nmax_parallel_tasks = 2\n",
    )
    .unwrap();
    facade_delegate_session_task(f.repo.path(), Some("parent".into()), "worker", prompt)
        .unwrap()
        .session_task_id
}

#[rstest::rstest]
#[case(false)]
#[case(true)]
fn facade_release_and_status_cannot_complete_a_dirty_worktree(#[case] autocrlf: bool) {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    crate::test_support::git::run(
        f.repo.path(),
        &[
            "config",
            "core.autocrlf",
            if autocrlf { "true" } else { "false" },
        ],
    );
    let id = delegate(&f);
    let lease = f.manager.load(&id).unwrap();
    let original = std::fs::read(lease.path.join("tracked.txt")).unwrap();
    std::fs::write(lease.path.join("tracked.txt"), "preserve task history").unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).is_err());
    assert!(facade_update_session_task_status(f.repo.path(), &id, "completed").is_err());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "pending"
    );
    assert_eq!(
        std::fs::read_to_string(lease.path.join("tracked.txt")).unwrap(),
        "preserve task history"
    );
    std::fs::write(lease.path.join("tracked.txt"), original).unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).unwrap());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        SessionTaskStatus::Completed.to_string()
    );
}

#[test]
fn facade_missing_or_corrupt_lease_does_not_complete_task() {
    let _guard = crate::test_support::ENV_LOCK.blocking_lock();
    let f = Fixture::new();
    let id = delegate(&f);
    let lease = f.manager.load(&id).unwrap();
    std::fs::write(f.metadata_path(&id), b"{").unwrap();
    assert!(facade_release_session_task(f.repo.path(), &id).is_err());
    assert_eq!(
        facade_get_session_task(f.repo.path(), &id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "pending"
    );
    assert!(lease.path.exists());
}
