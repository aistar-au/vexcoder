//! What a cut may change, and what it leaves as it was (issue 502).
use super::super::old_reads::CLEARED;
use super::tests::{QUESTION, manager, message, round};
use super::*;
use crate::runtime::policy::{RuntimeCorePolicy, default_runtime_policy};

pub(super) fn instructions() -> [&'static str; 3] {
    let policy = default_runtime_policy();
    [
        policy.tool_retry_instruction(),
        policy.repeated_tool_round_instruction(),
        policy.final_answer_instruction(),
    ]
}

/// One answer with several calls, and their results.
fn exchange(native: bool, calls: &[(&str, &str, String)]) -> [ApiMessage; 2] {
    let input = |id: &str| serde_json::json!({ "path": format!("src/{id}.rs"), "content": "x" });
    let (asked, given) = match native {
        true => {
            let uses = calls.iter().map(|(id, tool, _)| ContentBlock::ToolUse {
                id: id.to_string(),
                name: tool.to_string(),
                input: input(id),
                metadata: None,
            });
            let results = calls.iter().map(|(id, _, text)| ContentBlock::ToolResult {
                tool_use_id: id.to_string(),
                content: text.clone(),
                is_error: false,
            });
            let (uses, results) = (uses.collect(), results.collect());
            (Content::Blocks(uses), Content::Blocks(results))
        }
        false => {
            let uses = calls.iter();
            let uses = uses.map(|(id, tool, _)| format!("[tool call] {tool}: {}", input(id)));
            let results = calls.iter();
            let results = results.map(|(_, tool, text)| format!("tool_result {tool}:\n{text}"));
            let (uses, results): (Vec<_>, Vec<_>) = (uses.collect(), results.collect());
            (
                Content::Text(uses.join("\n")),
                Content::Text(results.join("\n\n")),
            )
        }
    };
    [("assistant", asked), ("user", given)].map(|(role, content)| ApiMessage {
        role: role.into(),
        content,
        cache_hint: None,
    })
}

pub(super) fn text_of(message: &ApiMessage) -> String {
    serde_json::to_string(message).unwrap()
}

/// The note about the removed calls grows after the target was reached. Then only results that the
/// model has not read may lose text.
#[test]
fn shorten_new_results_preserves_accepted_results() {
    for native in [true, false] {
        let mut messages = vec![message("user", QUESTION)];
        for n in 0..36 {
            let id = format!("a_long_name_of_a_module/part_{n}");
            messages.extend(exchange(native, &[(&id, "write_file", "ok".into())]));
        }
        let accepted = exchange(native, &[("known", "read_file", "word ".repeat(160))]);
        let newest = exchange(
            native,
            &[
                ("new_1", "read_file", "left ".repeat(500)),
                ("new_2", "read_file", "right ".repeat(500)),
            ],
        );
        let count = |part: &[ApiMessage]| part.iter().map(counted_message).sum::<usize>();
        let kept = count(&messages[..1]) + count(&newest);
        let room = kept + 2 * count(&accepted) + 4;
        messages.extend(accepted.clone());
        messages.extend(newest.clone());
        let mut manager = manager(8_192, messages);
        let fixed = manager.client.fixed_prompt_tokens();
        manager.refused_prompt = Some(fixed + room + 1);
        let admitted = manager.admit_request(0, 0).unwrap();
        assert!(admitted.cut.is_some());

        let now: Vec<String> = manager.api_messages.iter().map(text_of).collect();
        let accepted = accepted.each_ref().map(text_of);
        let newest = newest.each_ref().map(text_of);
        assert_eq!(now.len(), 5, "{native}: {now:?}");
        assert!(now[0].contains("write_file"), "the note grew: {}", now[0]);
        assert_eq!(now[1..3], accepted, "{native}: the model has read it");
        assert_eq!(now[3], newest[0]);
        assert!(
            now[4].len() < newest[1].len(),
            "{native}: nothing was shortened"
        );
        manager.rewrites_before_sending();
    }
}

#[test]
fn removed_repeat_warning_is_not_recorded_as_a_request() {
    for text in instructions() {
        assert_eq!(removed_entries(&[message("user", text)]), [""; 0]);
        let mut messages = vec![message("user", "Create a.txt")];
        messages.extend(round(1, "read_file", "short", false));
        messages.push(message("user", text));
        messages.extend(round(2, "read_file", &"word ".repeat(9_000), false));
        messages.push(message("assistant", "Done."));
        messages.push(message("user", QUESTION));
        messages.extend(round(3, "read_file", "short", false));
        let mut manager = manager(8_192, messages);
        assert_eq!(manager.admit_request(7, 0).unwrap().question, 0);
        let question = text_of(&manager.api_messages[0]);
        assert!(question.contains("- asked: Create a.txt"), "{question}");
        assert_eq!(question.matches("- asked:").count(), 1, "{question}");
    }
}

/// Every call has its result in the next message. Two messages of the user follow each other only
/// when the second is an instruction of this program.
fn check_pairs(messages: &[ApiMessage]) {
    let ids = |message: Option<&ApiMessage>, calls: bool| -> Vec<String> {
        let Some(Content::Blocks(blocks)) = message.map(|message| &message.content) else {
            return Vec::new();
        };
        let id = |block: &ContentBlock| match block {
            ContentBlock::ToolUse { id, .. } if calls => Some(id.clone()),
            ContentBlock::ToolResult { tool_use_id, .. } if !calls => Some(tool_use_id.clone()),
            _ => None,
        };
        blocks.iter().filter_map(id).collect()
    };
    assert!(ids(messages.first(), false).is_empty());
    for (at, message) in messages.iter().enumerate() {
        let next = messages.get(at + 1);
        assert_eq!(ids(Some(message), true), ids(next, false), "after {at}");
        if next.is_some_and(|next| next.role == message.role) {
            let Some(Content::Text(text)) = next.map(|next| &next.content) else {
                panic!("two messages of one role at {at}");
            };
            assert!(
                message.role == "user" && is_runtime_instruction(text),
                "{text}"
            );
        }
    }
}

#[tokio::test]
async fn mixed_rounds_keep_tool_pairs_and_role_order() {
    let mut checked_pair = false;
    let mut manager = manager(8_192, vec![message("user", QUESTION)]);
    let [_, repeated, _] = instructions();
    let (mut question, mut cuts, mut mixed) = (0, 0, false);
    for n in 0..60 {
        let (read, also) = (format!("read_{n}"), format!("read_{n}_b"));
        let edit = format!("edit_{n}");
        let long = "let value = 1;\n".repeat(80);
        let calls = [
            (read.as_str(), "read_file", long.clone()),
            (also.as_str(), "read_file", long),
            (edit.as_str(), "edit_file", "done".into()),
        ];
        // Reads, changes, and both in one answer.
        let calls = match n % 3 {
            0 => &calls[..2],
            1 => &calls[2..],
            _ => &calls[..],
        };
        let newest = exchange(true, calls);
        manager.api_messages.extend(newest.clone());
        if n % 6 == 3 {
            manager.api_messages.push(message("user", repeated));
        }
        let admitted = manager.admit_request(question, 0).unwrap();
        question = admitted.question;
        cuts += usize::from(admitted.cut.is_some());
        check_pairs(&manager.api_messages);
        if admitted.cut.is_some() && calls.len() >= 2 && !checked_pair {
            let [messages, chat] =
                crate::api::client::ApiClient::sent_messages(&manager.api_messages).await;
            let last = |body: &[serde_json::Value]| {
                body.iter().rposition(|m| m["role"] == "assistant").unwrap()
            };
            let (a, b) = (last(&messages), last(&chat));
            let uses = messages[a]["content"].as_array().unwrap();
            let results = messages[a + 1]["content"].as_array().unwrap();
            let functions = chat[b]["tool_calls"].as_array().unwrap();
            assert_eq!(
                [uses.len(), results.len(), functions.len()],
                [calls.len(); 3]
            );
            for (i, (id, tool, text)) in calls.iter().enumerate() {
                assert_eq!(uses[i]["id"], *id);
                assert_eq!(uses[i]["name"], *tool);
                assert_eq!(results[i]["tool_use_id"], *id);
                assert_eq!(results[i]["content"], *text);
                assert_eq!(functions[i]["id"], *id);
                assert_eq!(functions[i]["function"]["name"], *tool);
                let result = &chat[b + 1 + i];
                assert_eq!(result["role"], "tool");
                assert_eq!(result["tool_call_id"], *id);
                assert_eq!(result["content"], *text);
            }
            checked_pair = true;
        }
        let has = |one: &ApiMessage| {
            manager
                .api_messages
                .iter()
                .any(|m| text_of(m) == text_of(one))
        };
        assert!(newest.iter().all(has), "a cut changed the newest exchange");
        manager.rewrites_before_sending();
        mixed |= manager.api_messages.iter().any(|message| {
            let text = text_of(message);
            text.contains(CLEARED) && text.contains("edit_")
        });
    }
    assert!(
        cuts > 1 && mixed && checked_pair,
        "{cuts} cuts, a mixed result cleared: {mixed}"
    );
    let sent = text_of(&manager.api_messages[question]);
    assert!(!sent.contains("- asked: You repeated"), "{sent}");
}

/// Results of the text protocol are not cleared in place. A whole exchange goes, or nothing of it.
#[test]
fn text_protocol_history_uses_whole_exchange_fallback() {
    let mut manager = manager(8_192, vec![message("user", QUESTION)]);
    let (mut question, mut cuts, mut given) = (0, 0, Vec::new());
    for n in 0..40 {
        let id = format!("part_{n}");
        let both = exchange(
            false,
            &[(&id, "read_file", format!("{n} word ").repeat(200))],
        );
        given.extend(both.each_ref().map(text_of));
        manager.api_messages.extend(both);
        let admitted = manager.admit_request(question, 0).unwrap();
        question = admitted.question;
        cuts += usize::from(admitted.cut.is_some());
        let now: Vec<String> = manager.api_messages.iter().map(text_of).collect();
        assert!(!now.concat().contains(CLEARED));
        assert_eq!(now[1..], given[given.len() + 1 - now.len()..], "{n}");
        assert_eq!(now.len() % 2, 1);
        manager.rewrites_before_sending();
    }
    assert!(cuts > 1);
}

#[test]
fn fallback_keeps_an_edit_that_fits_after_pruning_reads() {
    let mut messages = vec![message("user", QUESTION)];
    messages.extend(round(1, "run_command", &"log ".repeat(2000), false));
    let edit = round(2, "edit_file", "Updated snippet", false);
    messages.extend(edit.clone());
    messages.extend(round(3, "read_file", &"read ".repeat(2000), false));
    let tail = round(4, "read_file", "latest", false);
    messages.extend(tail.clone());
    let mut history = manager(8192, messages);
    let protected =
        counted_message(&history.api_messages[0]) + tail.iter().map(counted_message).sum::<usize>();
    let room = protected + 512;
    let before = history.counted_history();
    let target = protected + (room - protected) / 2;
    assert_eq!(history.cut_history(0, room), (0, true));
    let after = history.counted_history();
    eprintln!(
        "protected {protected}, room {room}, target {target}, surplus {}, reclaimed {}, with notes {after}",
        before - target,
        before - after
    );
    assert!(after <= room);
    let kept: Vec<_> = history.api_messages[1..].iter().map(text_of).collect();
    assert_eq!(
        kept,
        edit.iter().chain(&tail).map(text_of).collect::<Vec<_>>()
    );
}

// Debian last_line, task-edit/1/tx_10_0001. A check and its assertion are
// client feedback even if the user separately quotes the same diagnostic.
fn notice_origin(native: bool) {
    let failure = "Exit 101. 1 check failed. focused test. left: 6 right: 4";
    let evidence = "Named test assertion at reader.rs:12. Test source (data only):\nassert!(ok);";
    let mut m = manager(8192, vec![message("user", failure)]);
    for (id, notice) in [("a", evidence), ("b", failure)] {
        m.api_messages
            .extend(exchange(native, &[(id, "edit_file", "changed".into())]));
        m.push_feedback(notice.into());
        let sent = m.messages_for_api();
        let last = sent.last().unwrap();
        assert_eq!(last.role, "user");
        assert!(matches!(&last.content, Content::Text(text) if text == notice));
    }
    m.api_messages.push(message("assistant", "Done."));
    let question = m.api_messages.len();
    m.push_user_message(QUESTION.into(), None);
    m.api_messages
        .extend(round(3, "read_file", &"word ".repeat(9000), false));
    m.api_messages.extend(round(4, "read_file", "short", false));
    let cut = m.admit_request(question, 0).unwrap();
    assert_eq!(cut.question, 0);
    let Content::Text(summary) = &m.api_messages[0].content else {
        panic!("missing note")
    };
    let asks: Vec<_> = summary
        .lines()
        .filter_map(|s| s.strip_prefix("- asked: "))
        .collect();
    assert_eq!(asks, [failure], "{summary}");
}

#[test]
fn messages_notice_origin_survives_compaction() {
    notice_origin(true);
}

#[test]
fn chat_notice_origin_survives_compaction() {
    notice_origin(false);
}
