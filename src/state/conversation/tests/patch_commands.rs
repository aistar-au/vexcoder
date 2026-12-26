//! What the program says about Git and about commands, so that the next call of the model can work.
use super::patches::{RECORDED, RULES, call, git, source, text, with};
use super::*;
use crate::config::SearchConfig;
use serde_json::{Value, json};
use std::fs;

#[test]
fn git_says_that_there_is_nothing_to_show() {
    let dir = with(RULES, &source(RULES));
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "."]);
    let user = ["-c", "user.name=a", "-c", "user.email=a@example.invalid"];
    git(&dir, &[&user[..], &["commit", "-q", "-m", "a"]].concat());
    let files = ToolOperator::new(dir.path().to_path_buf());
    let ask = |tool, input: Value| {
        let config = SearchConfig::default();
        call_tool_routing_with_config(&files, tool, &input, &config).unwrap()
    };
    assert_eq!(ask("git_status", json!({"short": true})), "No changes.");
    assert!(ask("git_diff", json!({})).starts_with("No changes."));
    assert_eq!(
        ask("git_diff", json!({"cached": true})),
        "Nothing is staged."
    );
    call(&dir, RULES, RECORDED).unwrap();
    assert!(
        ask("git_diff", json!({}))
            .contains("+            PolicyAction::Prompt(ApprovalScope::Session),")
    );
}

#[tokio::test]
async fn the_help_after_a_corrupt_patch_works_with_git_apply() {
    let before = source(RULES);
    let dir = with(RULES, &before);
    git(&dir, &["init", "-q"]);
    // The tool launches its own Git process, outside the fixture helper's -c options.
    git(&dir, &["config", "--local", "core.autocrlf", "false"]);
    let file = dir.path().join("change.patch");
    fs::write(&file, RECORDED).unwrap();
    let files = ToolOperator::new(dir.path().to_path_buf());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let manager = ConversationManager::new_with_hooks(client, files, vec![]);
    let run = async |args: Value| {
        let input = json!({"command": "git", "args": args});
        let (tx, rx) = mpsc::unbounded_channel();
        let approval = approval_responder(rx, true);
        let limit = Duration::from_secs(20);
        let told =
            manager.execute_tool_with_timeout_with_updates("run_command", &input, limit, Some(&tx));
        let told = told.await.unwrap();
        drop(tx);
        approval.await.unwrap().unwrap();
        told
    };
    let told = run(json!(["apply", "change.patch"])).await;
    assert!(
        told.contains("corrupt patch") && told.contains("git apply --recount"),
        "{told}"
    );
    assert_eq!(text(&dir, RULES), before);
    fs::write(&file, format!("{RECORDED}\n")).unwrap();
    let told = run(json!(["apply", "--recount", "change.patch"])).await;
    assert!(
        told.starts_with("exit_code: 0") && !told.contains("apply_patch"),
        "{told}"
    );
    // Both ways give the same file.
    let other = with(RULES, &before);
    call(&other, RULES, RECORDED).unwrap();
    assert_eq!(text(&dir, RULES), text(&other, RULES));
}
