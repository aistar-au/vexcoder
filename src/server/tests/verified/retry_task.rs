use super::*;
use std::path::Path;

mod cut;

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
                    text.contains("No workspace changes recorded. Task remains incomplete."),
                    "{text}"
                );
            }
        }
    }
}
