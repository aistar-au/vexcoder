//! The task document holds every call with the arguments that its tool receives.
use super::cut_answers::{call, ended, run};
use super::*;
use crate::runtime::task_document::PulseEntry;

fn data(value: serde_json::Value) -> String {
    format!("data: {value}")
}

fn text(content: &str) -> Vec<String> {
    vec![
        data(json!({ "type": "content_block_start", "index": 0,
            "content_block": { "type": "text", "text": "" } })),
        data(json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "text_delta", "text": content } })),
    ]
}

/// Name, arguments and output of every recorded call, in order.
fn records(manager: &ConversationManager) -> Vec<(String, serde_json::Value, String)> {
    let document = manager.task_doc.as_ref().unwrap();
    let entries = &document.completed_turns[0].entries;
    let output = |wanted: &str| {
        entries.iter().find_map(|entry| match entry {
            PulseEntry::ToolResult {
                tool_call_id,
                output,
                ..
            } if tool_call_id == wanted => Some(output.clone()),
            _ => None,
        })
    };
    entries
        .iter()
        .filter_map(|entry| match entry {
            PulseEntry::ToolCall {
                id, name, input, ..
            } => Some((name.clone(), input.clone(), output(id).unwrap_or_default())),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn plan_05_different_calls_with_the_same_result_are_no_repeat() -> Result<()> {
    let mut answers: Vec<_> = (0..6)
        .map(|n| {
            let input = json!({ "path": format!("{n}.txt") }).to_string();
            ended(call("read_file", &input), "tool_use")
        })
        .collect();
    answers.push(ended(text("Done"), "end_turn"));
    let dir = tempfile::tempdir()?;
    for n in 0..6 {
        std::fs::write(dir.path().join(format!("{n}.txt")), "same")?;
    }
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(answers)));
    let mut manager = ConversationManager::new(client, ToolOperator::new(dir.path().to_path_buf()));
    assert_eq!(manager.send_message("Read all".into(), None).await?, "Done");
    let document = serde_json::to_string(&manager.task_doc)?;
    for n in 0..6 {
        assert!(
            document.contains(&format!("{{\"path\":\"{n}.txt\"}}")),
            "{n}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn plan_05_mixed_pieces_stay_with_their_call() -> Result<()> {
    let start = |index: u32, id: &str| {
        data(json!({ "type": "content_block_start", "index": index,
            "content_block": { "type": "tool_use", "id": id, "name": "write_file", "input": {} } }))
    };
    let piece = |index: u32, part: &str| {
        data(json!({ "type": "content_block_delta", "index": index,
            "delta": { "type": "input_json_delta", "partial_json": part } }))
    };
    let stop = |index: u32| data(json!({ "type": "content_block_stop", "index": index }));
    let answer = vec![
        start(0, "a"),
        start(1, "b"),
        piece(0, r#"{"path":"a.txt","con"#),
        piece(1, r#"{"path":"b.t"#),
        piece(0, r#"tent":"first"}"#),
        piece(1, r#"xt","content":"second"}"#),
        stop(1),
        stop(0),
    ];
    let (dir, manager, outcome) = run(vec![
        ended(answer, "tool_use"),
        ended(text("Done"), "end_turn"),
    ])
    .await?;
    outcome?;
    let inputs: Vec<_> = records(&manager).into_iter().map(|(_, i, _)| i).collect();
    assert_eq!(
        inputs,
        [
            json!({ "path": "a.txt", "content": "first" }),
            json!({ "path": "b.txt", "content": "second" }),
        ]
    );
    assert_eq!(std::fs::read_to_string(dir.path().join("b.txt"))?, "second");
    Ok(())
}

#[tokio::test]
async fn plan_05_every_way_to_write_a_call_gives_the_same_record() -> Result<()> {
    let written = |t: &str| ended(text(t), "end_turn");
    let same = [
        ended(
            call("read_file", r#"{"path":"a.txt","limit":1}"#),
            "tool_use",
        ),
        ended(
            call("read_file", r#"{"file_path":"a.txt","limit":1}"#),
            "tool_use",
        ),
        written(
            r#"<tool_call>{"name":"read_file","arguments":{"path":"a.txt","limit":1}}</tool_call>"#,
        ),
        written(
            "<function=read_file>\n<parameter=path>\na.txt\n</parameter>\n<parameter=limit>\n1\n</parameter>\n</function>",
        ),
    ];
    for answer in same {
        let shown = answer.join("\n");
        let (_dir, manager, outcome) = run(vec![answer, ended(text("Done"), "end_turn")]).await?;
        outcome?;
        let found = records(&manager);
        assert_eq!(found.len(), 1, "{shown}");
        assert_eq!(found[0].0, "read_file");
        assert_eq!(
            found[0].1,
            json!({ "path": "a.txt", "limit": 1 }),
            "{shown}"
        );
    }
    Ok(())
}

/// A failed call has its arguments once in the next request. The error, the ID and the record stay.
#[tokio::test]
async fn plan_08_a_failed_call_repeats_no_arguments() -> Result<()> {
    let input = json!({ "path": "a.txt", "content": "unique_marker\n".repeat(600) });
    let native = ended(call("write_file", &input.to_string()), "tool_use");
    let written = json!({ "name": "write_file", "arguments": input });
    let written = ended(
        text(&format!("<tool_call>{written}</tool_call>")),
        "end_turn",
    );
    for (answer, is_native) in [(native, true), (written, false)] {
        let (dir, manager, outcome) = run(vec![answer, ended(text("Done"), "end_turn")]).await?;
        outcome?;
        assert!(!dir.path().join("a.txt").exists());
        let found = records(&manager);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, input);
        assert!(found[0].2.contains("500-line limit"));

        let mut calls = Vec::new();
        let mut results = Vec::new();
        for message in &manager.api_messages {
            match &message.content {
                Content::Blocks(blocks) => {
                    for block in blocks {
                        match block {
                            ContentBlock::ToolUse { id, input, .. } => {
                                calls.push((id.clone(), input.clone()));
                            }
                            ContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                is_error,
                            } => {
                                assert!(*is_error);
                                results.push((tool_use_id.clone(), content.clone()));
                            }
                            _ => {}
                        }
                    }
                }
                Content::Text(text) if text.starts_with("tool_error ") => {
                    results.push((String::new(), text.clone()));
                }
                Content::Text(_) => {}
            }
        }
        assert_eq!(results.len(), 1);
        let (id, result) = &results[0];
        assert!(result.contains("Tool write_file failed.\nError:") == is_native);
        assert!(result.contains("500-line limit") && result.contains("Suggested next step"));
        assert_eq!(result.contains("unique_marker"), !is_native);
        if is_native {
            assert_eq!(calls, [(id.clone(), input.clone())]);
        }
    }
    Ok(())
}
