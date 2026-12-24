use super::*;
use crate::api::client::{ApiClient, MockStreamProducer, ServerInfo};
use crate::api::mock_client::MockApiClient;
use crate::runtime::backend::SignalStream;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub(super) const QUESTION: &str = "Which file sets the default temperature?";

pub(super) fn message(role: &str, text: impl Into<String>) -> ApiMessage {
    ApiMessage {
        role: role.into(),
        content: Content::Text(text.into()),
        cache_hint: None,
    }
}

pub(super) fn round(id: usize, tool: &str, result: &str, is_error: bool) -> [ApiMessage; 2] {
    let input = serde_json::json!({ "path": format!("src/{id}.rs"), "content": "x" });
    let call = ContentBlock::ToolUse {
        id: id.to_string(),
        name: tool.into(),
        input,
        metadata: None,
    };
    let result = ContentBlock::ToolResult {
        tool_use_id: id.to_string(),
        content: result.into(),
        is_error,
    };
    [("assistant", call), ("user", result)].map(|(role, block)| ApiMessage {
        role: role.into(),
        content: Content::Blocks(vec![block]),
        cache_hint: None,
    })
}

pub(super) fn manager(window: u32, messages: Vec<ApiMessage>) -> ConversationManager {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    client.set_server_info(ServerInfo {
        n_ctx: window,
        ..ServerInfo::default()
    });
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    manager.api_messages = messages;
    manager
}

fn json(manager: &ConversationManager) -> Vec<String> {
    let as_json = |message: &ApiMessage| serde_json::to_string(message).unwrap();
    manager.api_messages.iter().map(as_json).collect()
}

/// About 2,500 characters, the most that is recorded of one result.
fn long_result(round: usize) -> String {
    (0..60)
        .map(|line| format!("src/{round}.rs:{line}: let value_{line} = {round};\n"))
        .collect()
}

#[test]
fn plan_08_every_request_fits_from_4k_to_128k() {
    // A limit of 14 messages changes the start of the prompt in 73 of these 80 rounds.
    for (window, most_cuts) in [
        (4_096, 80),
        (8_192, 28),
        (16_384, 13),
        (32_768, 5),
        (65_536, 2),
        (131_072, 0),
    ] {
        let mut manager = manager(window, vec![message("user", QUESTION)]);
        let budget = manager.client.budget();
        let (mut question, mut cuts, mut last) = (0, 0, Vec::new());
        for id in 0..80 {
            let tool = if id == 1 { "write_file" } else { "read_file" };
            manager
                .api_messages
                .extend(round(id, tool, &long_result(id), false));
            let admitted = manager.admit_request(question, 0, false).unwrap();
            question = admitted.question;
            let reply = budget.reply_limit(admitted.prompt, 4_096);
            assert!(admitted.prompt + reply <= budget.window, "{window} {id}");
            assert!(reply >= budget.output);
            let now = json(&manager);
            match admitted.cut {
                Some(_) => cuts += 1,
                None => assert!(now.starts_with(&last), "{window} {id}: the start changed"),
            }
            last = now;
            // The question stays, and every call has its result.
            let Content::Text(text) = &manager.api_messages[question].content else {
                panic!("the question is text");
            };
            assert!(text.starts_with(QUESTION));
            assert_eq!(manager.api_messages.len() % 2, 1);
            assert_eq!(manager.api_messages[question + 1].role, "assistant");
            assert!(last.last().unwrap().contains(&format!("src/{id}.rs:59")));
            let written = last.iter().any(|m| m.contains("write_file"));
            assert_eq!(written, id > 0, "{window} {id}: the write is still known");
        }
        assert!(cuts <= most_cuts, "{window}: {cuts} cuts");
    }
}

#[test]
fn plan_08_shortened_result_can_be_read_again() {
    let mut manager = manager(8_192, vec![message("user", QUESTION)]);
    let read = |manager: &mut ConversationManager| {
        let input = serde_json::json!({ "path": "src/1.rs" });
        let content = Ok("middle ".repeat(9_000));
        manager.format_tool_result_for_history("read_file", &input, &content, true)
    };
    let first = read(&mut manager);
    manager
        .api_messages
        .extend(round(1, "read_file", &first.repeat(20), false));
    manager.admit_request(0, 0, false).unwrap();
    assert!(json(&manager)[2].contains("chars omitted"));
    assert!(read(&mut manager).contains("Content for model context:"));
}

#[test]
fn plan_08_new_results_are_shortened_before_the_pulse_fails() {
    let mut messages = vec![message("user", QUESTION)];
    messages.extend(round(1, "read_file", &"word ".repeat(9_000), false));
    let mut manager = manager(8_192, messages);
    let admitted = manager.admit_request(0, 0, false).unwrap();
    assert!(admitted.cut.is_none() && admitted.prompt <= manager.client.budget().prompt);
    assert!(json(&manager)[2].contains("chars omitted"));
}

#[test]
fn plan_08_room_is_made_for_a_larger_answer_only_when_it_is_missing() {
    let build = |rounds: usize| {
        let mut messages = vec![message("user", QUESTION)];
        for id in 0..rounds {
            messages.extend(round(id, "write_file", &long_result(id), false));
        }
        manager(16_384, messages)
    };
    for (rounds, wanted, cut) in [(2, 4_096, false), (9, 0, false), (9, 8_192, true)] {
        let mut manager = build(rounds);
        let admitted = manager.admit_request(0, wanted, false).unwrap();
        assert_eq!(admitted.cut.is_some(), cut, "{rounds} {wanted}");
        let reply = manager.client.reply_limit(admitted.prompt, wanted);
        assert!(admitted.prompt + reply <= 16_384);
        assert!(reply >= wanted.min(8_192), "{rounds} {wanted}: {reply}");
    }
    // The question and the newest exchange alone leave less. The request is sent all the same.
    let mut manager = manager(8_192, vec![message("user", "word ".repeat(2_500))]);
    assert!(manager.admit_request(0, 8_192, false).is_ok());
}

#[test]
fn plan_08_history_leaves_only_when_the_real_prompt_needs_the_room() {
    // Measured with a 3-bit coder: the server turns the tool list into 1.6 times the local
    // count, so every prompt has a fixed surplus. The history has almost none.
    let mut manager = manager(16_384, vec![message("user", QUESTION)]);
    let budget = manager.client.budget();
    let surplus = 2_000;
    let actual = |counted: usize| counted + surplus;
    let (mut question, mut cuts) = (0, 0);
    let first = manager.admit_request(question, 0, false).unwrap();
    let mut counted = first.counted;
    manager.token_ratio.observe(actual(counted) as u64, counted);
    for id in 0..40 {
        manager
            .api_messages
            .extend(round(id, "read_file", &long_result(id), false));
        let before = actual(manager.client.fixed_prompt_tokens(false) + manager.counted_history());
        let new = before - actual(counted);
        let admitted = manager.admit_request(question, 0, false).unwrap();
        (question, counted) = (admitted.question, admitted.counted);
        if admitted.cut.is_some() {
            cuts += 1;
            // The factor is at most 3, and only the new exchange is estimated with it.
            assert!(before + 2 * new > budget.prompt, "{id}: cut at {before}");
        }
        assert!(actual(counted) <= budget.prompt, "{id}");
        assert!(admitted.prompt >= actual(counted), "{id}: counted too low");
        manager.token_ratio.observe(actual(counted) as u64, counted);
    }
    assert!(cuts > 0);
}

type Seen = Arc<Mutex<Vec<String>>>;

/// Refuses every prompt with more than `most` messages. Keeps what it was sent.
struct Refusing(Seen, usize, bool);

impl MockStreamProducer for Refusing {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> Result<SignalStream> {
        let text = serde_json::to_string(messages)?;
        let characters = text.len() as u64;
        self.0.lock().unwrap().push(text);
        if messages.len() > self.1 {
            if self.2 {
                let numbers = ContextExceeded {
                    n_prompt_tokens: 2_600 + characters / 4,
                    n_ctx: 8_192,
                };
                return Err(anyhow::Error::new(numbers).context("refused"));
            }
            bail!("request exceeds the available context size (8192 tokens)");
        }
        let done = r#"data: {"choices":[{"delta":{"content":"done"},"finish_reason":"stop"}]}"#;
        MockApiClient::new(vec![vec![done.into()]]).create_mock_stream(messages)
    }
}

#[tokio::test]
async fn plan_08_no_refused_prompt_is_sent_twice() -> Result<()> {
    for numbers in [false, true] {
        for (most, answered) in [(3, true), (0, false)] {
            let seen = Seen::default();
            let producer = Refusing(Arc::clone(&seen), most, numbers);
            let client = ApiClient::new_mock(Arc::new(producer));
            let mut manager = ConversationManager::new_mock(client, HashMap::new());
            for pulse in 0..6 {
                let ask = format!("request {pulse} {}", "word ".repeat(600));
                manager.api_messages.push(message("user", ask));
                manager.api_messages.push(message("assistant", "ok"));
            }
            let outcome = manager.send_message(QUESTION.into(), None).await;
            assert_eq!(outcome.is_ok(), answered, "{outcome:?}");
            if let Err(error) = outcome {
                assert!(
                    error.to_string().starts_with("context_too_small"),
                    "{error}"
                );
            }
            let seen = seen.lock().unwrap();
            // Every request is shorter than every prompt that was refused before it.
            let mut shortest_refused = usize::MAX;
            for request in seen.iter() {
                let messages: Vec<ApiMessage> = serde_json::from_str(request)?;
                let counted = messages.iter().map(counted_message).sum();
                assert!(counted < shortest_refused);
                if messages.len() > most {
                    shortest_refused = counted;
                }
            }
            assert!(seen.iter().all(|request| request.contains(QUESTION)));
            assert!((2..=6).contains(&seen.len()), "{}", seen.len());
            if numbers {
                assert_eq!(manager.client.budget().window, 8_192);
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn plan_08_question_that_cannot_fit_is_not_sent() -> Result<()> {
    let seen = Seen::default();
    let client = ApiClient::new_mock(Arc::new(Refusing(Arc::clone(&seen), 99, false)));
    client.learn_window(8_192);
    let mut manager = ConversationManager::new_mock(client, HashMap::new());
    let outcome = manager.send_message("word ".repeat(9_000), None).await;
    let error = outcome.unwrap_err().to_string();
    assert!(error.starts_with("context_too_small"), "{error}");
    assert!(seen.lock().unwrap().is_empty());
    Ok(())
}
