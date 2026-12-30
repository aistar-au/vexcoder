//! Run each scripted exchange once, then observe three projections.
use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::app::{ModelProtocol as Protocol, TuiMode, UiUpdate, runtime_tokio::sync::mpsc};
use crate::batch_mode::BatchMode;
use crate::local_api::{LocalApiMode, LocalApiTaskShared};
use crate::state::ConversationManager;
use crate::test_support::reads::Count;
use crate::test_support::{RuntimeContext as Context, RuntimeMode};
use serde_json::json;
use std::sync::{Mutex, atomic::AtomicBool};

/// Both the quoted answer and the file carry inert call syntax.
const IN_FILE: &str =
    "<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"b.txt\"}}</tool_call>";
const ANSWER: &str = "The file shows\n```\n<function=read_file><parameter=path>b.txt</parameter></function>\n```\nand no more.";
const JSON_CALL: &str =
    "<tool_call>\n{\"name\":\"read_file\",\"arguments\":{\"path\":\"a.txt\"}}\n</tool_call>";
const XML_CALL: &str = "<function=read_file>\n<parameter=path>\na.txt\n</parameter>\n</function>";

fn frames(items: &[Value]) -> String {
    items
        .iter()
        .map(|item| format!("data: {item}\n\n"))
        .collect()
}

fn chat(parts: &[&str], native: bool) -> String {
    let choice = |delta: Value, end: Value| json!({"choices":[{"index":0,"delta":delta,"finish_reason":end}]});
    let mut items: Vec<Value> = parts
        .iter()
        .map(|text| choice(json!({"content":text}), Value::Null))
        .collect();
    if native {
        items.push(choice(json!({"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"a.txt\"}"}}]}), Value::Null));
    }
    items.push(choice(
        json!({}),
        json!(if native { "tool_calls" } else { "stop" }),
    ));
    frames(&items) + "data: [DONE]\n\n"
}

fn messages(parts: &[&str], native: bool) -> String {
    let mut items = vec![
        json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"x","content":[]}}),
    ];
    if !parts.is_empty() {
        items.push(json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}));
        for text in parts {
            items.push(json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":text}}));
        }
        items.push(json!({"type":"content_block_stop","index":0}));
    }
    if native {
        items.push(json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"call_1","name":"read_file","input":{"path":"a.txt"}}}));
        items.push(json!({"type":"content_block_stop","index":1}));
    }
    let reason = if native { "tool_use" } else { "end_turn" };
    items.push(json!({"type":"message_delta","delta":{"stop_reason":reason}}));
    items.push(json!({"type":"message_stop"}));
    frames(&items)
}

/// Every form, as the first answer of a run. The second answer is the same text for all.
fn forms() -> Vec<(&'static str, Protocol, [String; 2])> {
    let wrapped = format!("<tool_call>\n{XML_CALL}\n</tool_call>");
    let (chat_api, messages_api) = (Protocol::ChatCompat, Protocol::MessagesV1);
    let split = |text: &'static str| {
        let (a, rest) = text.split_at(7);
        let (b, c) = rest.split_at(rest.len() - 9);
        ["Looking.\n", a, b, c]
    };
    let mut forms = Vec::new();
    for (name, parts, native) in [
        ("native", vec!["Looking.\n"], true),
        ("JSON", vec!["Looking.\n", JSON_CALL], false),
        ("JSON in parts", split(JSON_CALL).to_vec(), false),
        ("parameters", vec!["Looking.\n", XML_CALL], false),
        ("parameters in parts", split(XML_CALL).to_vec(), false),
        ("wrapped", vec!["Looking.\n", &wrapped], false),
        ("written, then native", vec!["Looking.\n", JSON_CALL], true),
    ] {
        forms.push((
            name,
            chat_api,
            [chat(&parts, native), chat(&[ANSWER], false)],
        ));
        forms.push((
            name,
            messages_api,
            [messages(&parts, native), messages(&[ANSWER], false)],
        ));
    }
    forms
}

// Only a result can be observed by multiple modes. Decisions stay with the caller.
fn project(u: &UiUpdate) -> Option<UiUpdate> {
    use UiUpdate::*;
    Some(match u {
        TranscriptLine(line) => TranscriptLine(line.clone()),
        StreamDelta(text) => StreamDelta(text.clone()),
        StreamBlockStart { index, block } => StreamBlockStart {
            index: *index,
            block: block.clone(),
        },
        StreamBlockDelta { index, delta } => StreamBlockDelta {
            index: *index,
            delta: delta.clone(),
        },
        StreamBlockComplete { index } => StreamBlockComplete { index: *index },
        PulseComplete => PulseComplete,
        ServerMetadata(_) | ToolCallArgumentsUpdated { .. } => return None,
        Error(msg) | StreamError { message: msg, .. } => panic!("{msg}"),
        _ => panic!("unexpected update in a read-only pulse"),
    })
}

async fn capture(protocol: Protocol, script: [String; 2]) -> (Value, String, Vec<String>) {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("a.txt");
    let b = root.path().join("b.txt");
    std::fs::write(&a, format!("{IN_FILE}\n")).unwrap();
    std::fs::write(&b, "unexpected read").unwrap();
    let (count, other) = (Count::start(&a), Count::start(&b));
    let producer = Arc::new(MockApiClient::new(
        script.into_iter().map(|s| vec![s]).collect(),
    ));
    let client = ApiClient::new_mock(producer.clone());
    let manager =
        ConversationManager::new(client, crate::tools::ToolOperator::new(root.path().into()));
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut ctx = Context::new(manager, tx, tokio_util::sync::CancellationToken::new());
    let mut config = Config::default_for_tui();
    config.working_dir = root.path().into();
    config.model_protocol = protocol;
    let mut screen = TuiMode::new_with_config(None, config);
    let mut batch = BatchMode::new("check".into(), Default::default(), None, None);
    let (send, mut frames) = mpsc::unbounded_channel();
    let mut shared =
        LocalApiTaskShared::new("check".into(), send, Arc::new(AtomicBool::new(false)), 0);
    shared.turn_in_progress = true;
    let first = shared
        .run
        .normalizer
        .start_pulse(1, Some("hello".into()))
        .unwrap();
    LocalApiMode::emit_envelopes(&mut shared, Ok(vec![first]));
    let mut api = LocalApiMode::new(Arc::new(Mutex::new(shared)));
    screen.on_user_input("hello".into(), &mut ctx);
    loop {
        let update = rx.recv().await.unwrap();
        let last = matches!(update, UiUpdate::PulseComplete);
        if let Some(copy) = project(&update) {
            api.on_model_update(copy, &mut ctx);
            if !last {
                batch.on_model_update(project(&update).unwrap(), &mut ctx);
            }
        }
        screen.on_model_update(update, &mut ctx);
        if last {
            break;
        }
    }
    batch.finish_projection();
    let mut signals = Vec::new();
    while let Ok(raw) = frames.try_recv() {
        signals.push(serde_json::from_str::<Value>(&raw).unwrap()["signal"].take());
    }
    let mut text = String::new();
    let mut calls = vec![];
    for signal in &signals {
        match signal["type"].as_str().unwrap() {
            "transcript_block_delta" => text.push_str(signal["delta"].as_str().unwrap()),
            "tool_call_started" => calls.push(json!([signal["tool_name"], signal["arguments"]])),
            "tool_call_completed" => calls.push(signal["output"].clone()),
            _ => {}
        }
    }
    assert_eq!(
        signals.last().unwrap()["status"],
        "completed",
        "{signals:#?}"
    );
    assert_eq!((count.get(), other.get(), producer.remaining()), (1, 0, 0));
    let record: Value = serde_json::from_str(&batch.output_lines()[0]).unwrap();
    let mut rows = screen.history_lines();
    rows.retain(|r| !r.starts_with("[ttft"));
    (
        json!({"text":text,"calls":calls}),
        record["response"].as_str().unwrap().into(),
        rows,
    )
}

#[tokio::test]
async fn plan_00_one_call_three_consumers() {
    let mut native = None;
    let mut seen = std::collections::BTreeSet::new();
    for (name, protocol, script) in forms() {
        assert!(seen.insert(format!("{protocol:?} {name}")));
        let view = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            capture(protocol, script),
        )
        .await
        .unwrap();
        let (api, batch, screen) = &view;
        assert_eq!(
            api["text"],
            format!("Looking.\n{ANSWER}"),
            "{name} {protocol:?}"
        );
        assert_eq!(api["calls"].as_array().unwrap().len(), 2);
        assert_eq!(api["calls"][0], json!(["read_file",{"path":"a.txt"}]));
        assert!(api["calls"][1].as_str().unwrap().contains(IN_FILE));
        assert!(batch.ends_with(ANSWER), "batch lost quoted text: {batch:?}");
        assert!(
            screen
                .iter()
                .any(|row| row.contains(ANSWER.lines().nth(2).unwrap())),
            "{screen:#?}"
        );
        assert_eq!(
            &view,
            native.get_or_insert(view.clone()),
            "{name} {protocol:?}"
        );
    }
    assert_eq!(seen.len(), 14);
}

#[tokio::test]
async fn plan_05_visibility() {
    let check = |proto,
                 build: fn(&[&str], bool) -> String,
                 secret: &'static str,
                 answer: &'static str| async move {
        let first = build(&["<think>", secret, "</think>Searching.\n"], true);
        let last = build(&[secret, "</thi", "nk>", answer], false);
        let (api, batch, screen) = capture(proto, [first, last]).await;
        let captured = format!("{api:?}{batch}{screen:?}");
        for marker in ["private-a", "private-b"] {
            assert!(!captured.contains(marker));
        }
        assert_eq!(api["text"], format!("Searching.\n{answer}"));
        assert_eq!(batch, answer);
        assert!(screen.iter().any(|row| row.contains(answer)));
    };
    tokio::join!(
        check(Protocol::ChatCompat, chat, "private-a", "reply-a"),
        check(Protocol::MessagesV1, messages, "private-b", "reply-b")
    );
}
