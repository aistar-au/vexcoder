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

async fn interleave_workspace_searches(warm_before: bool) -> Result<()> {
    let env = crate::test_support::ENV_LOCK.lock().await;
    crate::test_support::test_remove_var(&env, "VEX_EMBEDDING_PROVIDER");
    let config = crate::config::SearchConfig::default();
    let first = TempDir::new()?;
    let second = TempDir::new()?;
    for (root, symbol) in [(&first, "renamed_symbol"), (&second, "another_symbol")] {
        std::fs::create_dir(root.path().join("src"))?;
        std::fs::write(
            root.path().join("src/old_name.rs"),
            format!("pub fn {symbol}() {{}}\n"),
        )?;
    }
    let a = ToolOperator::new(first.path().into());
    let b = ToolOperator::new(second.path().into());
    let find = |op: &ToolOperator| {
        call_tool_routing(
            op,
            "codebase_search",
            &json!({"query":"symbol","max_results":5}),
        )
    };
    let warm = |root: &TempDir| {
        assert_eq!(
            warm_codebase_index_with_config(root.path(), &config).map(|chunks| chunks.len()),
            Some(1)
        )
    };
    warm(&first);
    if warm_before {
        warm(&second);
    }
    let before = find(&a)?;
    assert!(
        before.contains("src/old_name.rs:1-1") && before.contains("renamed_symbol"),
        "{before}"
    );
    assert!(!before.contains("another_symbol"));
    call_tool_routing(
        &a,
        "rename_file",
        &json!({"old_path":"src/old_name.rs","new_path":"src/new_name.rs"}),
    )?;
    if !warm_before {
        warm(&second);
    }
    let after = find(&a)?;
    assert!(
        after.contains("src/new_name.rs:1-1") && after.contains("renamed_symbol"),
        "{after}"
    );
    assert!(!after.contains("src/old_name.rs") && !after.contains("another_symbol"));
    let other = find(&b)?;
    assert!(
        other.contains("src/old_name.rs:1-1") && other.contains("another_symbol"),
        "{other}"
    );
    assert!(!other.contains("src/new_name.rs") && !other.contains("renamed_symbol"));
    let manager =
        ConversationManager::new(ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))), a);
    let result = manager
        .execute_tool_with_timeout_with_updates(
            "codebase_search",
            &json!({"query":"symbol"}),
            Duration::from_secs(5),
            None,
        )
        .await?;
    assert!(
        result.contains("src/new_name.rs:1-1") && !result.contains("another_symbol"),
        "{result}"
    );
    Ok(())
}

#[tokio::test]
async fn workspace_index_survives_another_warmup_before_search() -> Result<()> {
    interleave_workspace_searches(true).await
}

#[tokio::test]
async fn workspace_index_survives_another_warmup_after_rename() -> Result<()> {
    interleave_workspace_searches(false).await
}

#[test]
fn workspace_index_respects_search_filters_on_the_same_root() -> Result<()> {
    let temp = TempDir::new()?;
    std::fs::write(
        temp.path().join("sample.rs"),
        "pub fn visible_symbol() {}\n",
    )?;
    let op = ToolOperator::new(temp.path().into());
    let config = crate::config::SearchConfig::default();
    let query = json!({"query":"visible_symbol"});
    warm_codebase_index_with_config(temp.path(), &config);
    for restricted in [
        crate::config::SearchConfig {
            exclude: vec!["sample.rs".into()],
            ..config.clone()
        },
        crate::config::SearchConfig {
            max_file_size: 1,
            ..config.clone()
        },
    ] {
        let result = call_tool_routing_with_config(&op, "codebase_search", &query, &restricted)?;
        assert!(!result.contains("sample.rs"), "{result}");
        force_full_reindex_with_config(temp.path(), &restricted.exclude, restricted.max_file_size);
        assert!(call_tool_routing(&op, "codebase_search", &query)?.contains("sample.rs"));
    }
    Ok(())
}

#[test]
fn workspace_index_refreshes_each_view_with_its_own_exclusions() -> Result<()> {
    let temp = TempDir::new()?;
    std::fs::write(temp.path().join("start.rs"), "pub fn shared_symbol() {}\n")?;
    let operator = ToolOperator::new(temp.path().into());
    let filtered = crate::config::SearchConfig {
        exclude: vec!["renamed.rs".into()],
        ..Default::default()
    };
    let query = json!({"query":"shared_symbol"});
    let restricted =
        || call_tool_routing_with_config(&operator, "codebase_search", &query, &filtered);
    let all = || call_tool_routing(&operator, "codebase_search", &query);
    assert!(restricted()?.contains("start.rs"));
    assert!(all()?.contains("start.rs"));
    call_tool_routing(
        &operator,
        "rename_file",
        &json!({"old_path":"start.rs","new_path":"renamed.rs"}),
    )?;
    let visible = all()?;
    assert!(
        visible.contains("renamed.rs") && !visible.contains("start.rs"),
        "{visible}"
    );
    let hidden = restricted()?;
    assert!(
        !hidden.contains("renamed.rs") && !hidden.contains("start.rs"),
        "{hidden}"
    );
    Ok(())
}

#[test]
fn moving_a_directory_refreshes_nested_files_in_both_search_views() -> Result<()> {
    let temp = TempDir::new()?;
    let nested = temp.path().join("before/nested");
    std::fs::create_dir_all(&nested)?;
    std::fs::write(nested.join("item.rs"), "pub fn moved_symbol() {}\n")?;
    std::fs::write(temp.path().join("other.rs"), "pub fn moved_symbol() {}\n")?;
    let operator = ToolOperator::new(temp.path().into());
    let filtered = crate::config::SearchConfig {
        exclude: vec!["other.rs".into()],
        ..Default::default()
    };
    let query = json!({"query":"moved_symbol"});
    let views = || -> Result<_> {
        Ok([
            call_tool_routing(&operator, "codebase_search", &query)?,
            call_tool_routing_with_config(&operator, "codebase_search", &query, &filtered)?,
        ])
    };
    for (i, view) in views()?.iter().enumerate() {
        assert!(view.contains("before/nested/item.rs"), "{view}");
        assert_eq!(view.contains("other.rs"), i == 0);
    }
    call_tool_routing(
        &operator,
        "rename_file",
        &json!({"old_path":"before","new_path":"after"}),
    )?;
    for (i, view) in views()?.iter().enumerate() {
        assert!(!view.contains("before/nested/item.rs"), "{view}");
        assert!(view.contains("after/nested/item.rs"), "{view}");
        assert_eq!(view.contains("other.rs"), i == 0);
    }
    Ok(())
}
