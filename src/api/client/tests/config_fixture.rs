use super::*;
use crate::runtime::backend::{ModelBackendKind, ModelProtocol, ToolCallMode};

pub(super) fn local_stream_test_config(
    url: String,
    protocol: ModelProtocol,
) -> crate::config::Config {
    let mut config = crate::config::Config::default_for_tui();
    config.model_name = "local/test-model".to_string();
    config.model_url = url;
    config.model_token = None;
    config.model_backend = ModelBackendKind::LocalRuntime;
    config.model_protocol = protocol;
    config.tool_call_mode = ToolCallMode::Structured;
    config
}

#[test]
fn the_system_prompt_lists_only_the_tools_of_the_session() {
    let prompt = |policy| {
        let mut config = Config::default_for_tui();
        config.tool_policy = policy;
        ApiClient::new(&config)
            .expect("client")
            .test_system_prompt()
    };
    assert!(prompt(ToolPolicy::Full).starts_with(BASE_SYSTEM_PROMPT));
    let listed = |prompt: String| {
        let line = prompt
            .split_once("Available tools are exactly: ")
            .unwrap()
            .1;
        line.split_once('.').unwrap().0.to_owned()
    };
    let plan = prompt(ToolPolicy::Plan);
    assert!(plan.contains("git tools: git_status, git_diff, git_log, git_show, git_output.\n"));
    let plan = listed(plan);
    assert!(plan.split(", ").all(is_readonly_tool), "{plan}");
    assert_eq!(listed(prompt(ToolPolicy::Chat)), "none");
}
