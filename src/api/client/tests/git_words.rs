//! What the model is told about the lines of a Git result. The request has no other place where it
//! could learn this.
use super::*;

fn description(name: &str) -> String {
    let tools = tool_definitions_for_policy(ToolPolicy::Full, &[]);
    let mut tools = tools.as_array().unwrap().iter();
    let tool = tools.find(|tool| tool["name"] == name).unwrap();
    tool["description"].as_str().unwrap().to_owned()
}

/// " M part1.txt" was taken for a file that is ready for the commit.
#[test]
fn git_status_names_its_two_columns() {
    assert!(description("git_status").contains("first column staged, second column unstaged"));
}

/// The first line of a page has the place of the page itself and the cursor of the next one.
/// "gives the cursor" fitted both, and the model asked for the first page again.
#[test]
fn git_output_names_the_one_cursor_to_send() {
    assert!(description("git_output").contains("ends with the cursor to send, or with END"));
}
