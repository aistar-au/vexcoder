//! The index of `codebase_search` belongs to one workspace, and a hit is what the file has now.
use super::*;
use crate::config::SearchConfig;
use crate::state::conversation::tools::codebase_search_for_tests;
use crate::state::conversation::tools::index;
use crate::state::conversation::tools::routing::call_tool_routing_with_config;
use std::fs;
use std::path::Path;

fn workspace(name: &str, value: usize) -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join(name), probe(value)).unwrap();
    dir
}

fn probe(value: usize) -> String {
    format!("pub fn shared_root_probe() -> usize {{ {value} }}\n")
}

fn tool(root: &Path, name: &str, input: serde_json::Value) -> String {
    let files = ToolOperator::new(root.into());
    call_tool_routing_with_config(&files, name, &input, &SearchConfig::default()).unwrap()
}

fn search(root: &Path) -> String {
    tool(
        root,
        "codebase_search",
        json!({"query": "shared_root_probe"}),
    )
}

#[test]
fn a_search_stays_in_its_workspace_from_one_to_another_and_back() {
    let _env = crate::test_support::ENV_LOCK.blocking_lock();
    let (first, second) = (workspace("first.rs", 41), workspace("second.rs", 42));
    for _ in 0..2 {
        let (a, b) = (search(first.path()), search(second.path()));
        assert!(
            a.contains("first.rs") && a.contains("41") && !a.contains("second.rs"),
            "{a}"
        );
        assert!(
            b.contains("second.rs") && b.contains("42") && !b.contains("first.rs"),
            "{b}"
        );
    }
    // A write in one of them leaves nothing of itself in the other.
    let input = json!({"path": "third.rs", "content": probe(43)});
    tool(second.path(), "write_file", input);
    assert!(!search(first.path()).contains("third.rs"));
    assert!(search(second.path()).contains("third.rs"));
}

#[tokio::test]
async fn the_search_of_a_running_pulse_stays_in_its_workspace() {
    let _env = crate::test_support::ENV_LOCK.lock().await;
    crate::test_support::test_remove_var(&_env, "VEX_EMBEDDING_PROVIDER");
    let (first, second) = (workspace("first.rs", 41), workspace("second.rs", 42));
    let query = json!({"query": "shared_root_probe"});
    for (root, own, other) in [
        (&first, "first.rs", "second.rs"),
        (&second, "second.rs", "first.rs"),
        (&first, "first.rs", "second.rs"),
    ] {
        let files = ToolOperator::new(root.path().into());
        let found = codebase_search_for_tests(&files, &SearchConfig::default(), &query).await;
        let found = found.unwrap();
        assert!(found.contains(own) && !found.contains(other), "{found}");
    }
}

#[test]
fn two_workspaces_can_be_searched_at_once() {
    let _env = crate::test_support::ENV_LOCK.blocking_lock();
    let (first, second) = (workspace("first.rs", 41), workspace("second.rs", 42));
    std::thread::scope(|scope| {
        for (root, own) in [(&first, "first.rs"), (&second, "second.rs")] {
            scope.spawn(move || {
                for _ in 0..40 {
                    let found = search(root.path());
                    assert!(
                        found.contains(own) && found.matches(".rs").count() == 1,
                        "{found}"
                    );
                }
            });
        }
    });
}

#[test]
fn an_index_that_is_finished_late_does_not_replace_a_newer_one() {
    let _env = crate::test_support::ENV_LOCK.blocking_lock();
    let (first, second) = (workspace("first.rs", 41), workspace("second.rs", 42));
    let settings = SearchConfig::default();
    let late = index::start_build_for_tests(first.path(), &settings);
    search(second.path());
    assert!(!late.publish_for_tests(), "the workspace is another one");
    assert!(search(second.path()).contains("second.rs"));

    // The same workspace, but a file changed while the index was built.
    let late = index::start_build_for_tests(second.path(), &settings);
    let input = json!({"path": "second.rs", "content": probe(43)});
    tool(second.path(), "write_file", input);
    assert!(!late.publish_for_tests(), "it has the old text");
    assert!(search(second.path()).contains("43"));
}

#[test]
fn other_settings_make_another_index() {
    let _env = crate::test_support::ENV_LOCK.blocking_lock();
    let dir = workspace("first.rs", 41);
    let files = ToolOperator::new(dir.path().into());
    let found = |settings: &SearchConfig| {
        let query = json!({"query": "shared_root_probe"});
        call_tool_routing_with_config(&files, "codebase_search", &query, settings).unwrap()
    };
    let without = SearchConfig {
        exclude: vec!["first.rs".into()],
        ..SearchConfig::default()
    };
    assert!(found(&SearchConfig::default()).contains("first.rs"));
    assert!(!found(&without).contains("first.rs"));
    assert!(found(&SearchConfig::default()).contains("first.rs"));
}

#[test]
fn a_change_that_no_tool_made_is_found() {
    let _env = crate::test_support::ENV_LOCK.blocking_lock();
    let dir = workspace("first.rs", 41);
    let path = dir.path().join("first.rs");
    let time = filetime::FileTime::from_unix_time(1, 0);
    filetime::set_file_mtime(&path, time).unwrap();
    assert!(search(dir.path()).contains("41"));

    // As long as before, and with the old time.
    fs::write(&path, probe(42)).unwrap();
    filetime::set_file_mtime(&path, time).unwrap();
    let found = search(dir.path());
    assert!(found.contains("42") && !found.contains("41"), "{found}");

    fs::rename(&path, dir.path().join("moved.rs")).unwrap();
    let found = search(dir.path());
    assert!(
        found.contains("moved.rs") && !found.contains("first.rs"),
        "{found}"
    );

    fs::remove_file(dir.path().join("moved.rs")).unwrap();
    assert!(!search(dir.path()).contains("moved.rs"));
}

/// Length and time are the old ones, and no hit leads to the file.
#[test]
fn a_name_that_is_new_in_a_file_is_found() {
    let _env = crate::test_support::ENV_LOCK.blocking_lock();
    let dir = workspace("first.rs", 41);
    let path = dir.path().join("first.rs");
    let time = filetime::FileTime::from_unix_time(1, 0);
    filetime::set_file_mtime(&path, time).unwrap();
    assert!(search(dir.path()).contains("41"));
    fs::write(&path, "pub fn brand_new_name() -> usize { 41999 }\n").unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), probe(41).len() as u64);
    filetime::set_file_mtime(&path, time).unwrap();
    let query = json!({"query": "brand_new_name"});
    let found = tool(dir.path(), "codebase_search", query);
    assert!(found.contains("41999"), "{found}");
}
