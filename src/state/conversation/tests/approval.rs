use super::broken_arguments::chat_call;
use super::cut_answers::{call, ended};
use super::*;

#[tokio::test]
async fn rename_file_refreshes_codebase_search_index() -> Result<()> {
    let _env_lock = crate::test_support::ENV_LOCK.lock().await;
    let temp = TempDir::new()?;
    let src_dir = temp.path().join("src");
    std::fs::create_dir_all(&src_dir)?;
    std::fs::write(src_dir.join("old_name.rs"), "pub fn renamed_symbol() {}\n")?;
    rebuild_codebase_index_for_tests(temp.path());
    let operator = ToolOperator::new(temp.path().to_path_buf());

    let before = call_tool_routing(
        &operator,
        "codebase_search",
        &json!({"query":"renamed_symbol","max_results":5}),
    )?;
    assert!(before.contains("src/old_name.rs:1-1"));

    call_tool_routing(
        &operator,
        "rename_file",
        &json!({"old_path":"src/old_name.rs","new_path":"src/new_name.rs"}),
    )?;

    let after = call_tool_routing(
        &operator,
        "codebase_search",
        &json!({"query":"renamed_symbol","max_results":5}),
    )?;
    assert!(after.contains("src/new_name.rs:1-1"));
    assert!(!after.contains("src/old_name.rs:1-1"));
    Ok(())
}

#[tokio::test]
async fn apply_patch_refreshes_codebase_search_index() -> Result<()> {
    let _env_lock = crate::test_support::ENV_LOCK.lock().await;
    let temp = TempDir::new()?;
    std::fs::create_dir_all(temp.path().join("src"))?;
    std::fs::write(temp.path().join("src/a.rs"), "pub fn early_symbol() {}\n")?;
    rebuild_codebase_index_for_tests(temp.path());
    let operator = ToolOperator::new(temp.path().to_path_buf());
    let patch =
        "@@ -1 +1,3 @@\n+// one\n+// two\n-pub fn early_symbol() {}\n+pub fn later_symbol() {}\n";
    let input = json!({"path": "src/a.rs", "patch": patch});
    call_tool_routing(&operator, "apply_patch", &input)?;
    let input = json!({"query": "later_symbol", "max_results": 5});
    let found = call_tool_routing(&operator, "codebase_search", &input)?;
    assert!(
        found.contains("src/a.rs:3-3") && !found.contains("early_symbol"),
        "{found}"
    );
    Ok(())
}

#[tokio::test]
async fn codebase_search_works_without_embeddings() -> Result<()> {
    let _env_lock = crate::test_support::ENV_LOCK.lock().await;
    crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_PROVIDER");
    let temp = TempDir::new()?;
    std::fs::create_dir_all(temp.path().join("src"))?;
    std::fs::write(
        temp.path().join("src/searchable.rs"),
        "pub fn semantic_fallback() {}\n",
    )?;
    rebuild_codebase_index_for_tests(temp.path());
    let operator = ToolOperator::new(temp.path().to_path_buf());
    let result = call_tool_routing(
        &operator,
        "codebase_search",
        &json!({"query":"semantic_fallback","max_results":5}),
    )?;
    assert!(
        result.contains("semantic_fallback") || result.contains("searchable.rs"),
        "search must find function without embeddings; result: {result}"
    );
    Ok(())
}

#[test]
fn mutating_tool_prompts_approval_when_env_is_off() {
    let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
    crate::test_support::test_set_var(&_env_lock, "VEX_TOOL_CONFIRM", "off");
    assert!(!tool_approval_enabled(false));
    assert!(tool_requires_confirmation("write_file"));
    let requires_approval =
        tool_approval_enabled(false) || tool_requires_confirmation("write_file");
    assert!(
        requires_approval,
        "write_file must request approval when VEX_TOOL_CONFIRM=off"
    );
}

/// The user decides on each change. The words of the request do not decide for them.
#[tokio::test]
async fn every_change_is_asked_for_whatever_the_wording() -> Result<()> {
    let wordings = [
        "Find the two mistakes",
        "Find and explain the mistakes",
        "Find and correct the mistakes",
        "Review the implementation and fix defects",
        "Find the mistakes without modifying files",
        "Find the two mistakes and correct them. Do not change the tests.",
        "Change the count in settings.toml to 5",
        "Replace the list with a set and show me the result",
    ];
    let input = json!({ "path": "a.txt", "content": "new" }).to_string();
    let mut wrong = Vec::new();
    for wording in wordings {
        for allowed in [false, true] {
            let messages = ended(call("write_file", &input), "tool_use");
            for answer in [chat_call(json!(input)), messages] {
                let dir = TempDir::new()?;
                let mock = MockApiClient::new(vec![answer, ended(vec![], "end_turn")]);
                let files = ToolOperator::new(dir.path().to_path_buf());
                let client = ApiClient::new_mock(Arc::new(mock));
                let mut manager = ConversationManager::new(client, files);
                let (sender, updates) = mpsc::unbounded_channel();
                let asked = approval_responder(updates, allowed);
                manager.send_message(wording.into(), Some(&sender)).await?;
                drop(sender);
                let asked = asked.await??;
                let written = dir.path().join("a.txt").exists();
                if asked != ["write_file"] || written != allowed {
                    wrong.push(format!("{wording}: asked {asked:?}, written {written}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}
