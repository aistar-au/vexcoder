#[test]
fn native_git_wire() {
    use super::selection::{tool_definitions_chat_compat_for_policy, tool_definitions_for_policy};
    use super::*;
    use serde_json::json;
    let mut dump = json!({});
    for (mode, policy, count) in [
        ("full", ToolPolicy::Full, 7),
        ("plan", ToolPolicy::Plan, 5),
        ("chat", ToolPolicy::Chat, 0),
    ] {
        let msg = tool_definitions_for_policy(policy, &[]);
        let chat = tool_definitions_chat_compat_for_policy(policy, &[]);
        let mut names = Vec::new();
        for t in msg.as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            let grammar = include_str!("../../../grammars/tool_call.gbnf");
            let spelling = serde_json::to_string(&serde_json::to_string(name).unwrap()).unwrap();
            assert!(grammar.contains(&spelling), "missing {name} in the grammar");
            if !name.starts_with("git_") {
                continue;
            }
            names.push(name);
            let f = chat
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["function"]["name"] == name)
                .unwrap();
            assert_eq!(f["function"]["parameters"], t["input_schema"]);
            assert_eq!(
                is_readonly_tool(name),
                !matches!(name, "git_add" | "git_commit")
            );
        }
        assert_eq!(names.len(), count);
        if mode == "full" {
            names.sort();
            assert_eq!(
                names,
                [
                    "git_add",
                    "git_commit",
                    "git_diff",
                    "git_log",
                    "git_output",
                    "git_show",
                    "git_status"
                ]
            );
        }
        dump[mode] = json!({"messages":msg,"chat":chat});
    }
    if let Some(path) = std::env::var_os("VEX_GIT_SCHEMAS") {
        std::fs::write(path, dump.to_string()).unwrap();
    }
}
