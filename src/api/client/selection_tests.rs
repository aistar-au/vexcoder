use super::super::{ApiClient, BASE_SYSTEM_PROMPT};
use super::*;
use crate::api::mock_client::MockApiClient;
use crate::runtime::token_count::token_count;
use serde_json::json;
use std::sync::Arc;

fn targeted(more: &[&str]) -> ToolSet {
    ToolSet::Targeted(more.iter().map(|name| name.to_string()).collect())
}

fn client(policy: ToolPolicy, set: ToolSet) -> ApiClient {
    let mut client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    client.tool_policy = policy;
    *client.tool_set.write().unwrap() = set;
    client
}

fn names(client: &ApiClient) -> Vec<String> {
    let tools = client.selected_tools();
    tools.iter().map(|tool| name_of(tool).into()).collect()
}

#[test]
fn a_targeted_task_gets_what_it_needs_and_what_is_permitted() {
    let of = |policy, more: &[&str]| names(&client(policy, targeted(more)));
    let base = ["read_file", "apply_patch", "edit_file", "search_files"];
    assert_eq!(of(ToolPolicy::Full, &[]), base);
    assert_eq!(of(ToolPolicy::Plan, &[]), ["read_file", "search_files"]);
    assert!(of(ToolPolicy::Chat, &[]).is_empty());
    // Pages come with the tool that makes them.
    let git = of(ToolPolicy::Full, &["git_diff"]);
    assert_eq!(git[4..], ["git_diff", "git_output"]);
    assert_eq!(of(ToolPolicy::Plan, &["git_add", "run_command"]).len(), 3);
}

#[test]
fn a_tool_that_was_not_offered_is_refused_by_name() {
    let client = client(ToolPolicy::Full, targeted(&[]));
    assert!(client.refused_tool("edit_file").is_none());
    for name in ["write_file", "git_commit", "bash"] {
        let reason = client.refused_tool(name).unwrap();
        assert!(
            reason.contains("not available here. Use read_file, "),
            "{reason}"
        );
    }
    assert!(client.refused_tool("nothing").is_none(), "dispatch answers");
}

#[test]
fn only_a_permitted_tool_can_be_admitted_and_the_count_follows() {
    let open = client(ToolPolicy::Full, targeted(&[]));
    let (before, head) = (open.fixed_prompt_tokens(), open.prompt_head());
    open.admit_tool("codebase_search").unwrap();
    assert!(open.fixed_prompt_tokens() > before);
    assert_ne!(open.prompt_head().tools, head.tools);
    assert!(open.refused_tool("codebase_search").is_none());
    assert!(open.admit_tool("codebase_search").is_err());
    assert!(open.admit_tool("nothing").is_err());
    // The other names of a tool that a call may have.
    open.admit_tool("bash").unwrap();
    assert!(names(&open).contains(&"run_command".to_string()));
    let closed = client(ToolPolicy::Plan, targeted(&[]));
    assert!(
        closed
            .admit_tool("run_command")
            .unwrap_err()
            .contains("read-only")
    );
    assert_eq!(names(&closed), ["read_file", "search_files"]);
}

#[test]
fn the_instructions_name_exactly_the_selected_tools() {
    let extra = [json!({ "name": "mcp.one.two", "description": "x", "input_schema": {} })];
    let full = select(ToolPolicy::Full, &ToolSet::Full, &[]);
    assert_eq!(guidance(BASE_SYSTEM_PROMPT, &full), BASE_SYSTEM_PROMPT);
    let with = guidance(
        BASE_SYSTEM_PROMPT,
        &select(ToolPolicy::Full, &ToolSet::Full, &extra),
    );
    assert!(with.contains("codebase_search, run_command, mcp.one.two. Shell"));
    let all: Vec<String> = full.iter().map(|tool| name_of(tool).into()).collect();
    for (policy, set) in [
        (ToolPolicy::Full, targeted(&[])),
        (ToolPolicy::Full, targeted(&["git_diff", "codebase_search"])),
        (ToolPolicy::Full, targeted(&["run_command", "write_file"])),
        (ToolPolicy::Plan, targeted(&[])),
        (ToolPolicy::Plan, ToolSet::Full),
        (ToolPolicy::Chat, ToolSet::Full),
    ] {
        let tools = select(policy, &set, &[]);
        let text = guidance(BASE_SYSTEM_PROMPT, &tools);
        let words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .collect();
        for name in &all {
            // "search" is also a word, and a list says which Git commands do not exist.
            if name != "search" {
                let offered = tools.iter().any(|tool| name_of(tool) == name);
                assert_eq!(
                    words.contains(&name.as_str()),
                    offered,
                    "{policy:?} {set:?} {name}\n{text}"
                );
            }
        }
        let approval = text.contains("requires explicit user approval");
        assert_eq!(approval, words.contains(&"run_command"));
    }
}

/// The first request has room for one result and a longer answer in the smallest window.
#[test]
fn the_targeted_start_is_small() {
    let start = |set| {
        let client = client(ToolPolicy::Full, set);
        client.fixed_prompt_tokens() + token_count("Rename the variable `total` in src/a.rs.")
    };
    let (full, small) = (start(ToolSet::Full), start(targeted(&[])));
    println!("counted here: full {full}, targeted {small}");
    assert!(small <= 1_400, "{small}");
    assert!(small * 2 < full, "{small} {full}");
}

#[test]
fn the_comparison_is_offered_only_when_it_is_named() {
    let has = |client: &ApiClient| names(client).iter().any(|name| name == "compare_records");
    for set in [ToolSet::Full, targeted(&[])] {
        let one = client(ToolPolicy::Plan, set);
        let before = names(&one).len();
        assert!(!has(&one) && one.refused_tool("compare_records").is_some());
        one.admit_tool("compare_records").unwrap();
        assert!(has(&one) && one.refused_tool("compare_records").is_none());
        assert_eq!(names(&one).len(), before + 1);
        assert!(one.admit_tool("compare_records").is_err());
    }
    assert!(!has(&client(
        ToolPolicy::Chat,
        targeted(&["compare_records"])
    )));
}
