//! Repeated lines in one workspace require read evidence from the pulse making the edit.
use super::reading::Reader;
use super::*;
use crate::runtime::PulseOutcome;
use crate::state::StreamBlock;
use std::fs;

const PATH: &str = "repeat.rs";
const OLD: &str = "fn repeated() {}";
const NEW: &str = "fn renamed() {}";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Deny,
    Cancel,
    Changed,
    Allow,
}

fn pulse(root: &Path) -> ConversationManager {
    let read = json!({"path":PATH,"offset":64,"limit":1});
    let edit = json!({"path":PATH,"old_str":OLD,"new_str":NEW});
    let responses = vec![
        super::call_bindings::chat(&[("call_1", "read_file", &read.to_string())], "tool_calls"),
        super::call_bindings::chat(&[("call_2", "edit_file", &edit.to_string())], "tool_calls"),
        plain_text_round("stop", "end"),
    ];
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(responses))).with_read_profile(
        crate::config::ReadProfile {
            targeted: true,
            context_tokens: Some(8192),
            ..Default::default()
        },
    );
    client.set_server_info(crate::api::client::ServerInfo {
        n_ctx: 8192,
        ..Default::default()
    });
    ConversationManager::new(client, ToolOperator::new(root.into()))
}

async fn exercise(case: Case) {
    let source = format!(
        "mod left {{\n{OLD}\n}}\n{}mod right {{\n{OLD}\n}}\n",
        "// unchanged text between functions\n".repeat(59)
    );
    assert_eq!(source.lines().nth(63), Some(OLD));
    let mut first = Reader::new(PATH, &source);
    first.manager.tool_operator.begin_pulse();
    first.ask(1);
    let old = first.read(1, 40);
    first.answered();
    let root = first.dir.path().to_owned();
    let file = root.join(PATH);
    let activity = crate::test_support::reads::Count::start(&file);
    rebuild_codebase_index_for_tests(&root);
    let before = codebase_index_names_for_tests(&root);
    assert_eq!(before.iter().filter(|name| *name == "repeated").count(), 2);
    let mut second = pulse(&root);
    let cancel = second.cancel.clone();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut expected = source.clone();
    {
        let mut running =
            Box::pin(second.send_message("Rename the second function".into(), Some(&tx)));
        let mut read_result = false;
        let approval = loop {
            tokio::select! {
                result = &mut running => panic!("No edit approval: {result:?}"),
                update = rx.recv() => match update.unwrap() {
                    ConversationStreamUpdate::ToolApprovalRequest(request) => break request,
                    ConversationStreamUpdate::BlockStart {block:StreamBlock::ToolResult{is_error, ..}, ..} => {
                        assert!(!is_error);
                        read_result = true;
                    }
                    _ => {}
                }
            }
        };
        assert!(read_result);
        assert_eq!(approval.call_id.as_deref(), Some("tx_2_0001"));
        assert_eq!(approval.tool_name, "edit_file");
        first.read(45, 5);
        super::known_reads::cut(&mut first.manager);
        assert_eq!(
            first.seen(&old),
            crate::state::conversation::old_reads::CLEARED
        );
        first.answered();
        let error = call_tool_routing(
            &first.manager.tool_operator,
            "edit_file",
            &json!({"path":PATH,"old_str":OLD,"new_str":NEW}),
        )
        .unwrap_err();
        assert!(error.to_string().contains("must be unique"), "{error}");
        assert_eq!(fs::read(&file).unwrap(), source.as_bytes());
        assert_eq!(codebase_index_names_for_tests(&root), before);

        assert_eq!(activity.edits(), 0);
        match case {
            Case::Cancel => {
                cancel.cancel();
                drop(running);
                assert!(approval.response_tx.send(true).is_err());
                second.abandon_pulse(PulseOutcome::Cancelled, None);
            }
            Case::Deny | Case::Changed | Case::Allow => {
                if case == Case::Changed {
                    expected = source.replace("mod left", "mod west");
                    fs::write(&file, &expected).unwrap();
                }
                if case == Case::Allow {
                    expected =
                        source.replace("mod right {\nfn repeated", "mod right {\nfn renamed");
                    assert_ne!(source, expected);
                }
                approval.response_tx.send(case != Case::Deny).unwrap();
                assert_eq!(running.await.unwrap(), "end");
                let result = second.request_messages();
                let Content::Blocks(blocks) = &result[4].content else {
                    panic!("missing result")
                };
                let ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } = &blocks[0]
                else {
                    panic!("expected the edit result")
                };
                assert_eq!(tool_use_id, "call_2");
                assert_eq!(*is_error, case != Case::Allow);
                if case == Case::Deny {
                    assert!(content.contains("approval denied"), "{content}");
                } else if case == Case::Changed {
                    assert!(
                        content.contains("Read repeat.rs with read_file"),
                        "{content}"
                    );
                }
            }
        }
    }
    assert_eq!(activity.edits(), usize::from(case == Case::Allow));
    assert_eq!(fs::read(file).unwrap(), expected.as_bytes());
    if case == Case::Allow {
        let names = codebase_index_names_for_tests(&root);
        for name in ["repeated", "renamed"] {
            assert_eq!(names.iter().filter(|n| *n == name).count(), 1);
        }
        let result = call_tool_routing(
            &second.tool_operator,
            "codebase_search",
            &json!({"query":"renamed"}),
        )
        .unwrap();
        assert!(result.contains("repeat.rs:64-64"), "{result}");
    } else {
        assert_eq!(codebase_index_names_for_tests(&root), before);
    }
}

// Other suites warm the process-wide index while an approval is pending.
// Give each scenario the real index for the whole interval between assertions.
fn isolated() -> bool {
    const MARKER: &str = "VEX_TEST_EDIT_INDEX";
    if let Some(dir) = std::env::var_os(MARKER) {
        fs::write(Path::new(&dir).join("started"), []).unwrap();
        return true;
    }
    let dir = TempDir::new().unwrap();
    let marker = dir.path().join("started");
    let test = std::thread::current();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test.name().unwrap()])
        .env(MARKER, dir.path())
        .env("VEX_TOOL_CONFIRM", "0")
        .output()
        .unwrap();
    assert!(output.status.success() && marker.exists(), "{output:?}");
    false
}

#[tokio::test]
async fn two_pulses_keep_cleared_denied_cancelled_and_stale_edits_inert() {
    if !isolated() {
        return;
    }
    for case in [Case::Deny, Case::Cancel, Case::Changed] {
        tokio::time::timeout(Duration::from_secs(20), exercise(case))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn one_approved_edit_refreshes_the_index_at_the_read_occurrence() {
    if isolated() {
        tokio::time::timeout(Duration::from_secs(20), exercise(Case::Allow))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn default_read_lists_both_matches_until_context_selects_one() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(PATH);
    let source = format!("mod left {{\n{OLD}\n}}\n\n\n\n\nmod right {{\n{OLD}\n}}\n");
    fs::write(&file, &source).unwrap();
    let step = |id, name, input: serde_json::Value| {
        super::call_bindings::chat(&[(id, name, &input.to_string())], "tool_calls")
    };
    let replies = vec![
        step(
            "read",
            "read_file",
            json!({"path":PATH,"offset":9,"limit":1}),
        ),
        step(
            "ambiguous",
            "edit_file",
            json!({"path":PATH,"old_str":OLD,"new_str":NEW}),
        ),
        step(
            "unique",
            "edit_file",
            json!({
                "path":PATH,
                "old_str":format!("mod right {{\n{OLD}\n}}"),
                "new_str":format!("mod right {{\n{NEW}\n}}")
            }),
        ),
        plain_text_round("stop", "end"),
    ];
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(replies)));
    assert!(!client.targeted_reads());
    let mut manager = ConversationManager::new(client, ToolOperator::new(dir.path().into()));
    let (tx, rx) = mpsc::unbounded_channel();
    let decisions = super::hooks::approval_responder(rx, true);
    manager
        .send_message("Rename the second function".into(), Some(&tx))
        .await
        .unwrap();
    drop(tx);
    assert_eq!(
        decisions.await.unwrap().unwrap(),
        ["edit_file", "edit_file"]
    );
    let history = manager.request_messages();
    for (index, id, failed) in [
        (2, "read", false),
        (4, "ambiguous", true),
        (6, "unique", false),
    ] {
        let Content::Blocks(blocks) = &history[index].content else {
            panic!("missing result for {id}")
        };
        let ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } = &blocks[0]
        else {
            panic!("expected a tool result for {id}")
        };
        assert_eq!(tool_use_id, id);
        assert_eq!(*is_error, failed, "{content}");
        if failed {
            assert!(content.contains("lines 2, 9"), "{content}");
        } else if id == "read" {
            assert!(content.contains(OLD), "{content}");
        }
    }
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        source.replace("mod right {\nfn repeated", "mod right {\nfn renamed")
    );
}
