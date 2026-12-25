//! What the model is told about an answer and about the lines of a Git result. The request has
//! no other place where it could learn this.
use super::*;

fn description(name: &str) -> String {
    let tools = tool_definitions_for_policy(ToolPolicy::Full, &[]);
    let mut tools = tools.as_array().unwrap().iter();
    let tool = tools.find(|tool| tool["name"] == name).unwrap();
    tool["description"].as_str().unwrap().to_owned()
}

/// Right values with an explanation around them are not what "reply only with" asks for.
#[test]
fn the_prompt_asks_for_the_reply_that_the_user_described() {
    assert!(BASE_SYSTEM_PROMPT.contains("If the user says what to reply with, send only that."));
}

/// A subject such as "5642865e16" was taken for a second ID, and the log was read again.
#[test]
fn git_log_names_the_two_parts_of_a_line() {
    assert!(description("git_log").contains("its short ID, then its subject"));
}

/// " M part1.txt" was taken for a file that is ready for the commit.
#[test]
fn git_status_names_its_two_columns() {
    assert!(description("git_status").contains("first column staged, second column unstaged"));
}
