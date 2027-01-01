//! What the model and the user are told about Git follows the tools that this session has.
use super::*;
use crate::api::client::{BASE_SYSTEM_PROMPT, builtin_tool_schemas, is_readonly_tool};
use crate::config::Config;
use crate::git::GitTool;
#[cfg(unix)]
use crate::runtime::ConfiguredSandbox;
use crate::runtime::ToolPolicy;

fn git_tools() -> Vec<String> {
    let names = builtin_tool_schemas().map(|(name, _)| name);
    names.filter(|name| name.starts_with("git_")).collect()
}

async fn told(policy: ToolPolicy) -> Result<String> {
    let temp = TempDir::new()?;
    let mut config = Config::default_for_tui();
    config.tool_policy = policy;
    let client = ApiClient::new(&config)?;
    let mut manager = ConversationManager::new(client, ToolOperator::new(temp.path().into()));
    manager
        .send_message("Which git tools are available?".into(), None)
        .await
}

#[tokio::test]
async fn the_git_answer_names_the_tools_of_the_session() -> Result<()> {
    for policy in [ToolPolicy::Full, ToolPolicy::Plan, ToolPolicy::Chat] {
        let answer = told(policy).await?;
        let count = git_tools()
            .iter()
            .filter(|tool| answer.contains(tool.as_str()))
            .count();
        assert_eq!(
            count,
            match policy {
                ToolPolicy::Full => 7,
                ToolPolicy::Plan => 5,
                ToolPolicy::Chat => 0,
            }
        );
        for tool in git_tools() {
            let offered = match policy {
                ToolPolicy::Full => true,
                ToolPolicy::Plan => is_readonly_tool(&tool),
                ToolPolicy::Chat => false,
            };
            assert_eq!(
                answer.contains(&tool),
                offered,
                "{policy:?}: {tool}: {answer}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_schemas_the_grammar_and_the_prompt_follow_the_git_table() {
    let table: Vec<&str> = GitTool::ALL.iter().map(|tool| tool.name()).collect();
    assert_eq!(git_tools(), table, "schemas");

    let grammar = include_str!("../../../../grammars/tool_call.gbnf");
    let listed: Vec<&str> = grammar
        .lines()
        .filter_map(|line| line.split("\\\"").nth(1))
        .filter(|name| name.starts_with("git_"))
        .collect();
    assert_eq!(listed, table, "grammar");

    let named = format!("git tools: {}.", table.join(", "));
    assert!(BASE_SYSTEM_PROMPT.contains(&named), "prompt");
}

#[test]
fn a_git_schema_is_as_strict_as_the_check_of_its_call() {
    for (name, schema) in builtin_tool_schemas().filter(|(name, _)| name.starts_with("git_")) {
        // The check refuses an unknown field, so the schema has to say so.
        assert_eq!(schema["additionalProperties"], false, "{name}");
    }
}

/// The messages after one call, as the model would get them.
#[cfg(unix)]
async fn messages_after(
    folder: &std::path::Path,
    sandbox: ConfiguredSandbox,
    name: &str,
    arguments: serde_json::Value,
) -> Result<String> {
    use serde_json::json;
    let reply = |delta: serde_json::Value, finish: &str| {
        let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        vec![format!("data: {chunk}\n\ndata: [DONE]\n\n")]
    };
    let call = json!({"index":0,"id":"call_0","type":"function",
        "function":{"name":name,"arguments":arguments.to_string()}});
    let replies = vec![
        reply(json!({"tool_calls":[call]}), "tool_calls"),
        reply(json!({"content":"end"}), "stop"),
    ];
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(replies)));
    let mut manager =
        ConversationManager::new(client, ToolOperator::new(folder.into())).with_sandbox(sandbox);
    manager.send_message("Do it".into(), None).await?;
    Ok(serde_json::to_string(&manager.api_messages)?)
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_delegated_call_uses_the_sandbox_that_the_session_configured() -> Result<()> {
    let repo = TempDir::new()?;
    crate::test_support::git::init_repo(repo.path());
    let leases =
        crate::runtime::WorktreeLeaseManager::new(repo.path(), repo.path().join(".vex/state"));
    let lease = leases.lease_for_task("task", None, "worker", &leases.base_oid()?)?;
    std::fs::write(lease.path.join("tracked.txt"), "changed\n")?;

    let status =
        |sandbox| messages_after(&lease.path, sandbox, "git_status", serde_json::json!({}));
    let refused = status(ConfiguredSandbox::default()).await?;
    assert!(
        refused.contains("Git sandbox policy unsupported"),
        "{refused}"
    );
    #[cfg(target_os = "macos")]
    {
        let driver = crate::runtime::sandbox::MacosSandboxExec::new(None);
        let listed = status(ConfiguredSandbox::MacosExec(driver)).await?;
        assert!(listed.contains("M tracked.txt"), "{listed}");
    }

    // Past approval, the default sandbox still starts nothing.
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let session = ConversationManager::new(client, ToolOperator::new(lease.path.clone()));
    let command = serde_json::json!({"command":"true"});
    let limit = std::time::Duration::from_secs(5);
    let result =
        session.execute_tool_with_timeout_with_updates("run_command", &command, limit, None);
    let refused = result.await.expect_err("no command").to_string();
    assert!(refused.contains("No command ran"), "{refused}");
    Ok(())
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_hook_starts_nothing_after_the_lease_was_replaced() -> Result<()> {
    use crate::config::{HookConfig, HookOnFail, HookTrigger};
    let repo = TempDir::new()?;
    crate::test_support::git::init_repo(repo.path());
    let state = repo.path().join(".vex/state");
    let leases = crate::runtime::WorktreeLeaseManager::new(repo.path(), &state);
    let lease = leases.lease_for_task("task", None, "worker", &leases.base_oid()?)?;
    let hook = HookConfig {
        trigger: HookTrigger::PreTool,
        tool: "read_file".into(),
        command: "sh".into(),
        args: vec!["-c".into(), "echo ran > from-hook".into()],
        on_fail: HookOnFail::Abort,
    };
    let driver = crate::runtime::sandbox::MacosSandboxExec::new(None);
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let session = ConversationManager::new_with_hooks(
        client,
        ToolOperator::new(lease.path.clone()),
        vec![hook],
    )
    .with_sandbox(ConfiguredSandbox::MacosExec(driver));
    let marker = lease.path.join("from-hook");
    let read = || async {
        let (updates, asked) = tokio::sync::mpsc::unbounded_channel();
        let _answers = super::hooks::approval_responder(asked, true);
        let input = serde_json::json!({"path":"tracked.txt"});
        let limit = std::time::Duration::from_secs(20);
        let call = session.execute_tool_with_timeout_with_updates(
            "read_file",
            &input,
            limit,
            Some(&updates),
        );
        call.await
    };
    #[cfg(target_os = "macos")]
    {
        read().await?;
        std::fs::remove_file(&marker).expect("the hook of the session's lease ran");
    }

    // Still active and for this folder, but not the lease that the session began with.
    let record = state.join("worktree-leases/task.json");
    let replaced = "00000000-0000-4000-8000-000000000000";
    let saved = std::fs::read_to_string(&record)?;
    std::fs::write(&record, saved.replace(&lease.lease_id, replaced))?;
    let error = read().await.expect_err("another lease").to_string();
    assert!(error.contains("lease"), "{error}");
    assert!(!marker.exists(), "the hook ran");
    Ok(())
}
