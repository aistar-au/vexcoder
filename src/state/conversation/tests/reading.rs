//! A file and a conversation that reads it, through the code that reads a part, records a result and
//! admits the request.
use super::*;
use crate::api::client::ServerInfo;
use crate::state::conversation::results::RoundResults;
use std::fs;

pub(super) struct Reader {
    pub(super) dir: TempDir,
    pub(super) manager: ConversationManager,
    pub(super) path: String,
    calls: usize,
}

impl Reader {
    pub(super) fn new(path: &str, text: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))).with_read_profile(
            crate::config::ReadProfile {
                targeted: true,
                ..Default::default()
            },
        );
        client.set_server_info(ServerInfo {
            n_ctx: 8_192,
            ..ServerInfo::default()
        });
        let files = ToolOperator::new(dir.path().to_path_buf());
        Self {
            dir,
            manager: ConversationManager::new(client, files),
            path: path.into(),
            calls: 0,
        }
    }

    /// One call of the model. Gives its number, or the error when it did not run.
    pub(super) fn call(&mut self, input: serde_json::Value) -> Result<String> {
        self.calls += 1;
        let id = format!("call_{}", self.calls);
        self.call_as(&id, input, true, 6_000)?;
        Ok(id)
    }

    /// Gives what goes into the prompt. `native`: a call, and not a text that asks for one.
    pub(super) fn call_as(
        &mut self,
        id: &str,
        input: serde_json::Value,
        native: bool,
        most: usize,
    ) -> Result<String> {
        let manager = &mut self.manager;
        let (path, start) = manager.start_of_read(&input, 2_000)?;
        let files = &manager.tool_operator;
        let page = files.read_page(&path, &start, most)?;
        let mut round = RoundResults::new(native, most);
        let page = Some(Box::new(page));
        manager.add_result(
            id.into(),
            "read_file",
            &input,
            &Ok("".into()),
            page,
            &mut round,
        );
        let call = match native {
            true => Content::Blocks(vec![ContentBlock::ToolUse {
                id: id.into(),
                name: "read_file".into(),
                input,
                metadata: None,
            }]),
            false => Content::Text(format!("read_file {input}")),
        };
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: call,
            cache_hint: None,
        });
        let message = round.message();
        let text = match &message.content {
            Content::Text(text) => text.clone(),
            Content::Blocks(_) => result_in(&message, id).unwrap(),
        };
        manager.api_messages.push(message);
        manager.round = round;
        Ok(text)
    }

    pub(super) fn read(&mut self, offset: usize, limit: usize) -> String {
        let input = json!({ "path": self.path, "offset": offset, "limit": limit });
        self.call(input).unwrap()
    }

    /// The model answers a request with everything that was read so far.
    pub(super) fn answered(&mut self) {
        self.manager.accept_results();
    }

    pub(super) fn ask(&mut self, words: usize) {
        self.manager.api_messages.push(ApiMessage {
            role: "user".into(),
            content: Content::Text("word ".repeat(words)),
            cache_hint: None,
        });
    }

    pub(super) fn seen(&self, id: &str) -> String {
        let mut found = self.manager.api_messages.iter();
        found.find_map(|message| result_in(message, id)).unwrap()
    }

    /// Gives the line that was changed.
    pub(super) fn edit(&self, old: &str) -> Result<usize> {
        let files = &self.manager.tool_operator;
        files.edit_file_at(&self.path, old, "changed();")
    }

    pub(super) fn text(&self) -> String {
        fs::read_to_string(self.dir.path().join(&self.path)).unwrap()
    }

    /// The text is in the file more than once, and nothing says which one is meant.
    pub(super) fn refuses(&self, old: &str) {
        let before = self.text();
        let error = self.edit(old).expect_err(old).to_string();
        assert!(error.contains("must be unique"), "{error}");
        assert_eq!(self.text(), before);
    }
}

fn result_in(message: &ApiMessage, id: &str) -> Option<String> {
    let Content::Blocks(blocks) = &message.content else {
        return None;
    };
    blocks.iter().find_map(|block| match block {
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            ..
        } if tool_use_id == id => Some(content.clone()),
        _ => None,
    })
}

/// The bytes of the file in a result. Only the number in the first line says how many they are.
pub(super) fn payload(text: &str) -> &str {
    let (head, rest) = text.split_once('\n').expect(text);
    let (before, _) = head.split_once(" bytes from ").expect(text);
    let count = before.rsplit(' ').next().unwrap();
    assert_eq!(rest.len().to_string(), count, "{head}");
    rest
}

pub(super) fn next_offset(text: &str) -> Option<usize> {
    let (head, _) = text.split_once('\n')?;
    let (_, next) = head.split_once(", next offset ")?;
    next.strip_suffix(')')?.parse().ok()
}

pub(super) fn next_cursor(text: &str) -> Option<String> {
    let (head, _) = text.split_once('\n')?;
    let (_, next) = head.split_once(", next cursor ")?;
    Some(next.strip_suffix(')')?.into())
}

#[test]
fn plan_08_budget_numbered_evidence_survives_the_prompt_excerpt() {
    use crate::runtime::task_state::{StateEnvelope, TaskState};
    let mut reader = Reader::new("a.rs", "private source\n");
    let task = "evidence-test";
    let dir = TaskState::state_dir_from(reader.dir.path());
    TaskState::new(task.into()).save(&dir).unwrap();
    let state = || serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
    assert!(state().get("results").is_none());
    reader.manager.bind_task(task, None);
    let body = "abc";
    reader.manager.add_result(
        "search".into(),
        "search_files",
        &serde_json::json!({}),
        &Ok(body.into()),
        None,
        &mut RoundResults::new(true, 2),
    );
    reader.call(serde_json::json!({"path":"a.rs"})).unwrap();
    let checkpoint = state();
    let results = &checkpoint["results"];
    assert_eq!(results[0]["number"], 1);
    assert_eq!(results[0]["tool"], "search_files");
    assert_eq!(results[0]["call_id"], "search");
    assert_eq!(results[0]["bytes"], 3);
    assert_eq!(results[0]["lines"], 1);
    assert_eq!(
        results[0]["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(results[0]["kept"], true);
    assert_eq!(results[1]["number"], 2);
    assert_eq!(results[1]["kept"], false);
    assert_eq!(results[1]["path"], "a.rs");
    assert!(!checkpoint.to_string().contains("private source"));
    let folder = dir.join("evidence-test.run/evidence");
    assert_eq!(fs::read_to_string(folder.join("1")).unwrap(), body);
    assert!(!folder.join("2").exists());
}

#[tokio::test]
async fn result_receipts_identify_the_actual_request_after_reopen() {
    use crate::runtime::{
        ModelProtocol,
        task_state::{StateEnvelope, TaskState},
    };
    use axum::{Json, Router, http::HeaderMap, routing::post};
    use sha2::{Digest, Sha256};
    let digest = |s: &str| format!("{:x}", Sha256::digest(s));
    for (path, protocol) in [
        ("/v1/messages", ModelProtocol::MessagesV1),
        ("/v1/chat/completions", ModelProtocol::ChatCompat),
    ] {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let route = post(
            move |headers: HeaderMap, Json(payload): Json<serde_json::Value>| async move {
                tx.send((
                    headers["x-request-id"].to_str().unwrap().to_owned(),
                    payload,
                ))
                .unwrap();
                (
                    [("content-type", "text/event-stream")],
                    if path.ends_with("messages") {
                        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n"
                    } else {
                        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
                    },
                )
            },
        );
        let (server, addr) =
            crate::test_support::spawn_axum_server(Router::new().route(path, route)).await;
        let mut config = crate::config::Config::default_for_tui();
        config.model_url = format!("http://{addr}{path}");
        config.model_protocol = protocol;
        config.model_token = None;
        let mut reader = Reader::new("a.rs", "private source\n");
        let task = "receipt-test";
        let dir = TaskState::state_dir_from(reader.dir.path());
        TaskState::new(task.into()).save(&dir).unwrap();
        reader.manager.bind_task(task, None);
        reader.ask(1);
        let local = reader.read(1, 1);
        let mut m = reader.manager;
        m.provider_ids.insert(local.clone(), "remote-key".into());
        m.client = Arc::new(ApiClient::new(&config).unwrap());
        m.send_message("continue".into(), None).await.unwrap();
        let (id, q) = rx.recv().await.unwrap();
        server.abort();
        drop(m);
        let seen = if path.ends_with("messages") {
            &q["messages"][2]["content"][0]["content"]
        } else {
            &q["messages"][3]["content"]
        };
        let text = seen.as_str().unwrap();
        assert!(text.contains("private source"));
        let state =
            serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
        assert_eq!(state["results"][0]["call_id"], local);
        let receipt = &state["deliveries"][0];
        assert_eq!(receipt["request_id"], id);
        let shown = &receipt["results"][0];
        assert_eq!(shown["number"], 1);
        assert_eq!(shown["sha256"], digest(text));
        assert_eq!(shown["provider_sha256"], digest("remote-key"));
        assert!(!state.to_string().contains("private source"));
        assert!(!state.to_string().contains("remote-key"));
    }
}

// #571 evidence continuity. A reader of the saved index must be able to tell
// "sent without a link" and "not recorded" apart from "not sent".
#[test]
fn request_receipts_report_unlinked_results_and_missed_saves() {
    use crate::runtime::task_state::{StateEnvelope, TaskState};
    let mut reader = Reader::new("a.rs", "one\n");
    let task = "gap-test";
    let dir = TaskState::state_dir_from(reader.dir.path());
    TaskState::new(task.into()).save(&dir).unwrap();
    reader.manager.bind_task(task, None);
    reader.ask(1);
    reader.read(1, 1);
    let mut m = reader.manager;
    let text = |role: &str, text: &str| crate::types::ApiMessage {
        role: role.into(),
        content: crate::types::Content::Text(text.into()),
        cache_hint: None,
    };
    m.api_messages
        .push(text("user", "tool_result search_files:\na.rs:1: one"));
    m.api_messages
        .push(text("user", "Why does tool_result appear here?"));
    let send = |m: &mut ConversationManager, id: &str| {
        let request = m.messages_for_api();
        let stamp = crate::api::client::RequestStamp {
            id: id.into(),
            protocol: "messages",
            context_sha256: String::new(),
        };
        m.record_delivery(stamp, &request);
    };
    let lock = fs::File::options()
        .write(true)
        .open(dir.join("gap-test.run/evidence/lock"))
        .unwrap();
    fs2::FileExt::lock_exclusive(&lock).unwrap();
    for i in 0..64 {
        send(&mut m, &format!("lost {i}"));
    }
    fs2::FileExt::unlock(&lock).unwrap();
    send(&mut m, "first");
    send(&mut m, "second");
    drop(m);
    let state = serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
    let sent = state["deliveries"].as_array().unwrap();
    // 65 receipts waited for the lock and 64 of them fit.
    assert_eq!(sent.len(), 65);
    assert_eq!(sent[0]["request_id"], "lost 1");
    assert_eq!(sent[0]["missed_before"], 1);
    assert_eq!(sent[0]["results"].as_array().unwrap().len(), 1);
    assert_eq!(sent[0]["unlinked_results"], 1);
    assert_eq!(sent[63]["request_id"], "first");
    assert!(sent[64].get("missed_before").is_none(), "{}", sent[64]);
}

// #571 evidence continuity. A continued task adds to its index, and a reused
// call ID must never point a receipt at the result of an earlier call.
#[test]
fn request_receipts_continue_after_reopen_without_a_false_link() {
    use crate::runtime::task_state::{StateEnvelope, TaskState};
    let task = "continued";
    let mut reader = Reader::new("a.rs", "one\ntwo\n");
    let dir = TaskState::state_dir_from(reader.dir.path());
    TaskState::new(task.into()).save(&dir).unwrap();
    let send = |m: &mut ConversationManager, id: &str| {
        let request = m.messages_for_api();
        let stamp = crate::api::client::RequestStamp {
            id: id.into(),
            protocol: "messages",
            context_sha256: String::new(),
        };
        m.record_delivery(stamp, &request);
    };
    reader.manager.bind_task(task, None);
    reader.ask(1);
    send(&mut reader.manager, "before");
    reader.read(1, 1);
    send(&mut reader.manager, "after");

    let mut m = reader.manager;
    m.api_messages.clear();
    m.results = Default::default();
    send(&mut m, "reopened");
    let input = serde_json::json!({"path": "a.rs"});
    let save = |m: &mut ConversationManager, text: &str| {
        m.results
            .save(&dir, task, "reused", "search_files", &input, text)
    };
    save(&mut m, "first").unwrap();
    assert_eq!(m.results.numbers["reused"], 2);

    let lock = fs::File::options()
        .write(true)
        .open(dir.join("continued.run/evidence/lock"))
        .unwrap();
    fs2::FileExt::lock_exclusive(&lock).unwrap();
    assert!(save(&mut m, "second").is_err());
    fs2::FileExt::unlock(&lock).unwrap();
    assert!(!m.results.numbers.contains_key("reused"));

    let state = serde_json::to_value(StateEnvelope::load_for_task(&dir, task).unwrap()).unwrap();
    let ids: Vec<_> = state["deliveries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["request_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["before", "after", "reopened"]);
    assert_eq!(state["results"][0]["produced_by"], "before");
    assert_eq!(state["results"][1]["produced_by"], "reopened");
}
