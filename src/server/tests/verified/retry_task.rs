use super::*;
use std::path::Path;

mod cut;
mod remaining;

fn done(protocol: ModelProtocol) -> String {
    if protocol == ModelProtocol::ChatCompat {
        return "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"DONE\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into();
    }
    [
        json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"DONE"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}}),
        json!({"type":"message_stop"})
    ].into_iter().map(|frame|format!("data: {frame}\n\n")).collect()
}

async fn run(
    root: &Path,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    config.api_client.read_profile.context_tokens = Some(4096);
    config.api_client.read_profile.targeted = true;
    config.model_profile.max_tokens = 512;
    scripted(config, protocol, input, replies).await
}

fn six(root: &Path) -> (String, String) {
    let mut policy = declared_rename(root);
    let mut instruction = "Rename the six identifiers.\n1. Rename a to b in a.rs.".to_string();
    for n in 2..=6 {
        let file = format!("source{n}.rs");
        std::fs::write(
            root.join(&file),
            format!(
                "fn f(){{let old{n}=0;}}\n{}",
                "// more source text for the six requested changes in these files\n".repeat(90)
            ),
        )
        .unwrap();
        instruction.push_str(&format!("\n{n}. Rename old{n} to new{n} in {file}."));
        policy.push_str(&format!("\n[[task.bindings]]\nfile='{file}'\nidentifier='old{n}'\nreplacement='new{n}'\nscope={{function='f'}}"));
    }
    let input = policy.replace("'Rename a to b in a.rs.'", &format!("{instruction:?}"));
    (input, instruction)
}

fn user_text(request: &Value) -> String {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "user")
        .filter_map(|m| {
            m["content"]
                .as_str()
                .or_else(|| m["content"][0]["text"].as_str())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn retry_keeps_all_six_instructions_after_history_cuts() {
    for protocol in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        let (input, instruction) = six(root);
        let mut replies = Vec::new();
        for attempt in 1..=2 {
            for n in 2..=6 {
                replies.push(tool_reply(
                    protocol,
                    &format!("r{attempt}_{n}"),
                    "read_file",
                    json!({"path":format!("source{n}.rs")}),
                ));
            }
            replies.push(done(protocol));
        }
        replies.push(done(protocol));
        let (requests, _) = run(root, protocol, input, replies).await;
        let removed = "to make room";
        assert!(
            requests[..6]
                .iter()
                .any(|r| r.to_string().contains(removed)),
            "no initial cut on {protocol:?}"
        );
        assert!(
            requests[7..]
                .iter()
                .any(|r| r.to_string().contains(removed))
        );
        for (n, r) in requests.iter().enumerate() {
            // Admission reserves 256 tokens in addition to the reply. A
            // larger prompt would reduce this limit or prevent dispatch.
            assert_eq!(r["max_tokens"], 512);
            let text = user_text(r);
            assert_eq!(
                text.matches(&instruction).count(),
                1,
                "{protocol:?} request {}: {text}",
                n + 1
            );
            if n >= 6 {
                assert!(
                    text.contains("The workspace is unchanged. The task is incomplete.\nRename `a` to `b` in these lines, one line per edit:\n1: fn f(){let a=0;use_it(a);}"),
                    "{text}"
                );
            }
        }
    }
}

#[tokio::test]
async fn cleared_edits_stay_distinct_in_a_4096_token_window() {
    for protocol in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let (input, instruction) = six(root);
        std::fs::write(root.join("a.rs"), "fn f(){\nlet a=0;\nuse_it(a);\n}\n").unwrap();
        let edit = |id, old, new| {
            tool_reply(
                protocol,
                id,
                "edit_file",
                json!({"path":"a.rs","old_str":old,"new_str":new}),
            )
        };
        let mut replies = vec![
            edit("bind", "fn f(){\nlet a=0;", "fn f(){\nlet b=0;"),
            edit("miss", "use_it(missing);", "use_it(b);"),
            edit("use", "use_it(a);", "use_it(b);"),
        ];
        for attempt in 0..3 {
            for n in 2..=6 {
                replies.push(tool_reply(
                    protocol,
                    &format!("read{attempt}_{n}"),
                    "read_file",
                    json!({"path":format!("source{n}.rs")}),
                ));
            }
            replies.push(done(protocol));
        }
        let (requests, _) = run(root, protocol, input, replies).await;
        let mut saw_note = false;
        for request in requests {
            assert_eq!(request["max_tokens"], 512);
            let text = user_text(&request);
            assert!(text.contains(&instruction));
            if saw_note || text.contains("- edit_file: a.rs ->") {
                saw_note = true;
                assert!(
                    text.contains("- edit_file: a.rs -> partly done: `let a=0;` to `let b=0;`"),
                    "{protocol:?} {text}"
                );
                assert!(!text.contains("use_it(missing);"), "{text}");
                assert!(
                    text.contains("- edit_file: a.rs -> done: `use_it(a);` to `use_it(b);`"),
                    "{text}"
                );
            }
        }
        assert!(saw_note, "no edits cleared on {protocol:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){\nlet b=0;\nuse_it(b);\n}\n"
        );
    }
}

async fn scripted(
    config: Config,
    protocol: ModelProtocol,
    input: String,
    replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let expected = replies.len();
    let (requests, frames) =
        super::scripted_config(config, protocol, input, replies, expected, listener).await;
    (
        requests,
        frames.into_iter().map(|mut f| f["signal"].take()).collect(),
    )
}

mod guard_receipt;

#[cfg(test)]
mod text_limit;

// Saved accepted edits with a passing check before the task ended:
// Debian f2b62b6f task-edit/1/tx_26_0001, Windows 4ccc8401 task-edit/1/tx_3_0001,
// Duet 02e25379 task-edit/1/tx_28_0001.
async fn check_named_feedback(protocol: ModelProtocol, fail_first: bool) {
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    declared_rename(root);
    std::fs::write(root.join(".vex/validate.toml"),
        "[[commands]]\nlabel='focused'\nprogram='sh'\nargs=['-c','echo checked >> checks; grep -q fixed a.rs || { echo error: expected fixed; exit 7; }']\n").unwrap();
    let input = "[task]\nintent='edit'\ninstruction='Repair the function in a.rs.'".into();
    let write = |id, text| {
        tool_reply(
            protocol,
            id,
            "apply_patch",
            json!({"path":"a.rs","content":text}),
        )
    };
    let mut replies = vec![];
    if fail_first {
        replies.push(write("first", "fn partial() {}\n"));
    }
    replies.push(write("last", "fn fixed() {}\n"));
    replies.push(done(protocol));
    let (requests, events) = run(root, protocol, input, replies).await;
    let last = 1 + usize::from(fail_first);
    assert_eq!(requests.len(), last + 1, "{events:?}");
    if fail_first {
        assert!(requests[1].to_string().contains("error: expected fixed"));
    }
    assert!(
        requests[last]
            .to_string()
            .contains("Validation passed. Exit 0.")
    );
    assert_eq!(events.last().unwrap()["status"], "completed");
    assert_eq!(
        std::fs::read_to_string(root.join("checks"))
            .unwrap()
            .lines()
            .count(),
        last
    );
    assert!(!events.iter().any(|e| {
        e["line"]
            .as_str()
            .is_some_and(|s| s.starts_with("Edit attempt 2"))
    }));
}

#[tokio::test]
async fn named_check_after_edit_messages() {
    for fail in [false, true] {
        check_named_feedback(ModelProtocol::MessagesV1, fail).await;
    }
}

#[tokio::test]
async fn named_check_after_edit_chat() {
    for fail in [false, true] {
        check_named_feedback(ModelProtocol::ChatCompat, fail).await;
    }
}

#[tokio::test]
async fn six_renames_keep_native_feedback_until_all_bindings_match() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let (input, _) = six(root);
        let mut replies = vec![tool_reply(
            protocol,
            "first",
            "apply_patch",
            json!({"path":"a.rs","content":"fn f(){let b=0;use_it(b);}\n"}),
        )];
        replies.extend(vec![done(protocol); 3]);
        let (requests, _) = run(root, protocol, input, replies).await;
        assert!(requests.len() > 1);
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(b);}\n"
        );
        assert!(
            !requests
                .iter()
                .any(|r| r.to_string().contains("Validation passed."))
        );
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn failed_named_check_counts_only_when_the_model_stops() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        declared_rename(root);
        std::fs::write(root.join(".vex/validate.toml"),
            "[[commands]]\nlabel='focused'\nprogram='sh'\nargs=['-c','echo checked >> checks; echo error: missing change; exit 1']\n").unwrap();
        let task = "[task]\nintent='edit'\ninstruction='Repair a.rs.'".into();
        let mut replies = vec![tool_reply(
            protocol,
            "change",
            "apply_patch",
            json!({"path":"a.rs","content":"fn partial() {}\n"}),
        )];
        replies.extend(vec![done(protocol); 3]);
        let (requests, signals) = run(root, protocol, task, replies).await;
        assert_eq!(requests.len(), 4);
        assert!(requests[1].to_string().contains("error: missing change"));
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert_eq!(
            std::fs::read_to_string(root.join("checks"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
}
