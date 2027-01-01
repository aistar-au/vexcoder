//! What the model and the user are told about Git follows the tools that this session has.
use super::*;
use crate::api::client::{BASE_SYSTEM_PROMPT, builtin_tool_schemas, is_readonly_tool};
use crate::config::Config;
use crate::git::GitTool;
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
