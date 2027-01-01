//! The note about what was removed from the prompt.
use super::super::old_reads::CLEARED;
use super::tests::{QUESTION, manager, message, round};
use super::*;

#[test]
fn plan_08_earlier_pulses_go_first_and_leave_their_changes() {
    let mut messages = vec![message("user", "Create a.txt\nplease")];
    messages.extend(round(1, "write_file", "written", false));
    messages.extend(round(2, "run_command", "outcome unknown. Verify", true));
    messages.extend(round(3, "read_file", &"word ".repeat(9_000), false));
    messages.push(message("assistant", "Done."));
    messages.push(message("user", QUESTION));
    messages.extend(round(4, "read_file", "short", false));
    let mut manager = manager(8_192, messages);
    let admitted = manager.admit_request(8, 0).unwrap();
    assert_eq!((admitted.question, admitted.cut), (0, Some((11, 3))));
    let Content::Text(text) = &manager.api_messages[0].content else {
        panic!("text");
    };
    assert!(text.starts_with(QUESTION));
    for part in [
        "- asked: Create a.txt",
        "write_file",
        "-> done",
        "outcome unknown",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(
        !text.contains("read_file"),
        "a read changes nothing: {text}"
    );
}

#[test]
fn plan_08_note_survives_the_next_cut_and_stays_short() {
    let mut first = message("user", "one");
    add_note(&mut first, vec!["- write_file: a -> done".into()]);
    let entries = removed_entries(&[first]);
    assert_eq!(entries, ["- write_file: a -> done", "- asked: one"]);
    let mut question = message("user", QUESTION);
    for n in 0..100 {
        add_note(&mut question, vec![format!("- write_file: {n} -> done")]);
    }
    let Content::Text(text) = &question.content else {
        panic!("text");
    };
    assert_eq!(text.matches(NOTE).count(), 1);
    assert_eq!(
        text.split_once(NOTE).unwrap().1.lines().count(),
        NOTE_ENTRIES
    );
    assert!(text.contains("- older entries") && text.contains("99 -> done"));
}

#[test]
fn plan_08_note_names_the_reads_of_this_pulse_whose_results_are_gone() {
    let mut messages = vec![message("user", QUESTION)];
    messages.extend(round(1, "read_file", &"word ".repeat(9_000), false));
    messages.extend(round(2, "write_file", "written", false));
    messages.extend(round(3, "read_file", "newest", false));
    let mut manager = manager(8_192, messages);
    manager.admit_request(0, 0).unwrap();
    // First only the result goes and the call says what was read. The next cut takes the call.
    let sent = serde_json::to_string(&manager.api_messages).unwrap();
    assert!(sent.contains("src/1.rs") && sent.contains(CLEARED));
    let big = round(4, "read_file", &"word ".repeat(9_000), false);
    manager.api_messages.extend(big);
    let newest = round(5, "read_file", "newest", false);
    manager.api_messages.extend(newest);
    manager.admit_request(0, 0).unwrap();
    let Content::Text(text) = &manager.api_messages[0].content else {
        panic!("text");
    };
    let reads: Vec<&str> = text.lines().filter(|l| l.contains("read_file")).collect();
    assert!(
        matches!(reads[..], [read] if read.contains("src/1.rs") && read.ends_with(READ_REMOVED)),
        "{text}"
    );
    // The next pulse does not need them, and changes stay longer than reads.
    let entries = removed_entries(&manager.api_messages[..1]);
    assert!(!entries.iter().any(|entry| entry.contains("read_file")));
    let mut question = message("user", QUESTION);
    let read = format!("- read_file: a {READ_REMOVED}");
    add_note(
        &mut question,
        vec!["- write_file: a -> done".into(), read.clone(), read],
    );
    for n in 0..NOTE_ENTRIES - 1 {
        add_note(&mut question, vec![format!("- write_file: {n} -> done")]);
    }
    let Content::Text(text) = &question.content else {
        panic!("text");
    };
    assert!(!text.contains("read_file") && text.contains("38 -> done"));
}

#[test]
fn plan_08_note_retains_command_status_without_arguments_or_output() {
    let command = |id: &str, exit: u8| {
        let call = ContentBlock::ToolUse {
            id: id.into(),
            name: "run_command".into(),
            input: serde_json::json!({ "command": "python3", "args": [format!("{id}.py")] }),
            metadata: None,
        };
        let result = ContentBlock::ToolResult {
            tool_use_id: id.into(),
            content: format!("Tool run_command completed.\nOutput:\nexit_code: {exit}\nstdout:"),
            is_error: false,
        };
        [("assistant", call), ("user", result)].map(|(role, block)| ApiMessage {
            role: role.into(),
            content: Content::Blocks(vec![block]),
            cache_hint: None,
        })
    };
    let entries = removed_entries(&[command("bad", 1), command("good", 0)].concat());
    let failed = "- run_command -> failed or outcome unknown";
    assert_eq!(entries, [failed, "- run_command -> done"]);
}

#[test]
fn plan_08_note_gives_way_before_the_pulse_fails() {
    let note: Vec<String> = (0..30)
        .map(|n| format!("- run_command: sh long_script_{n}.sh --with an_option -> done"))
        .collect();
    let question = format!("{QUESTION}{NOTE}{}", note.join("\n"));
    let mut messages = vec![message("user", &question)];
    messages.extend(round(1, "run_command", "exit_code: 0", false));
    let mut manager = manager(8_192, messages);
    let fixed = manager.client.fixed_prompt_tokens();
    let entry = token_count(&note[0]);
    manager.refused_prompt = Some(fixed + manager.counted_history() - 10 * entry);
    manager.admit_request(0, 0).unwrap();
    let Content::Text(text) = &manager.api_messages[0].content else {
        panic!("text");
    };
    assert!(text.starts_with(QUESTION) && text.contains(OLDER), "{text}");
    assert!(!text.contains("script_1.sh") && text.contains("script_29.sh"));
    assert!(text.contains("script_15.sh"), "only as much as needed");
}

#[test]
fn plan_08_note_keeps_paths_without_copying_code_into_the_question() {
    for name in ["edit_file", "apply_patch", "write_file"] {
        let mut pair = round(1, name, "Updated snippet", false);
        let Content::Blocks(blocks) = &mut pair[0].content else {
            unreachable!()
        };
        let ContentBlock::ToolUse { input, .. } = &mut blocks[0] else {
            unreachable!()
        };
        *input = serde_json::json!({"path":"a.rs", "new_str":"private code","patch":"@@\n+private code","content":"private code"});
        assert_eq!(removed_entries(&pair), [format!("- {name}: a.rs -> done")]);
    }
}

/// A small model that lost its earlier calls began the task again, whatever the note said.
#[test]
fn plan_08_old_reads_are_cleared_before_any_call_is_removed() {
    let long = "word ".repeat(1_500);
    let mut messages = vec![message("user", QUESTION)];
    messages.extend(round(1, "read_file", &long, false));
    messages.extend(round(2, "edit_file", "Updated snippet", false));
    messages.extend(round(3, "read_file", "No such file", true));
    messages.extend(round(4, "read_file", &long, false));
    messages.extend(round(5, "read_file", &long, false));
    let mut manager = manager(8_192, messages);
    let admitted = manager.admit_request(0, 0).unwrap();
    assert_eq!(
        admitted.cut,
        Some((11, 11)),
        "it is told, and no call is gone"
    );
    let result = |at: usize| match &manager.api_messages[at].content {
        Content::Blocks(blocks) => match &blocks[0] {
            ContentBlock::ToolResult { content, .. } => content.clone(),
            _ => panic!("a result"),
        },
        Content::Text(text) => text.clone(),
    };
    assert_eq!(result(0), QUESTION, "the start of the prompt stays");
    assert_eq!(result(2), CLEARED);
    assert_eq!(
        (result(4), result(6)),
        ("Updated snippet".into(), "No such file".into())
    );
    assert_eq!(result(10), long, "the newest result stays");
}

#[test]
fn cut_keeps_the_real_question_or_drops_the_pulse() {
    use super::contract_tests::{instructions, text_of};
    for instruction in instructions() {
        let quoted = format!("Explain this instruction: \"{instruction}\"");
        let mut messages = vec![message("user", &quoted)];
        messages.extend(round(1, "read_file", &"long ".repeat(1_000), false));
        messages.push(message("user", instruction));
        messages.push(message("assistant", "Done."));
        messages.push(message("user", QUESTION));
        let count = |part: &[ApiMessage]| part.iter().map(counted_message).sum::<usize>();
        let protected = counted_message(&messages[5]);
        let room = protected + 2 * count(&messages[3..5]);
        let mut history = manager(8192, messages);
        let (question, changed) = history.cut_history(5, room);
        assert!(changed);
        assert_eq!(
            question, 0,
            "instruction became the first message: {instruction}"
        );
        assert_eq!(history.api_messages.len(), 1);
        let Content::Text(text) = &history.api_messages[0].content else {
            panic!()
        };
        assert!(text.starts_with(QUESTION));
        assert!(text.contains("- asked: Explain this instruction"));
        assert_eq!(text.matches("- asked:").count(), 1);

        let mut prior = vec![
            message("user", "Earlier"),
            message("assistant", "long ".repeat(1000)),
        ];
        prior.extend([
            message("user", &quoted),
            message("assistant", "Done."),
            message("user", QUESTION),
        ]);
        let room = protected + 2 * count(&prior[2..4]);
        let mut history = manager(8192, prior);
        assert_eq!(history.cut_history(4, room), (2, true));
        assert_eq!(
            text_of(&history.api_messages[0]),
            text_of(&message("user", &quoted))
        );
    }
}

#[tokio::test]
async fn cleared_edit_notes_keep_only_path_and_outcome_on_both_apis() {
    for (failed, outcome) in [(false, "done"), (true, "failed or outcome unknown")] {
        let mut messages = vec![message("user", "Earlier task")];
        let mut pair = round(1, "edit_file", "private result", failed);
        let Content::Blocks(blocks) = &mut pair[0].content else {
            unreachable!()
        };
        let ContentBlock::ToolUse { input, .. } = &mut blocks[0] else {
            unreachable!()
        };
        *input = serde_json::json!({
            "path":"src/item.rs",
            "old_str":"private source\nold_value()",
            "new_str":"private replacement\nnew_value()"
        });
        messages.extend(pair);
        messages.push(message("assistant", "word ".repeat(9000)));
        messages.push(message("user", QUESTION));
        messages.extend(round(2, "read_file", "current", false));
        let mut manager = manager(8192, messages);
        let admitted = manager.admit_request(4, 0).unwrap();
        assert_eq!(admitted.cut, Some((7, 3)));
        let expected = format!("- edit_file: src/item.rs -> {outcome}");
        for wire in crate::api::ApiClient::sent_messages(&manager.api_messages).await {
            let question = wire.iter().find(|m| m["role"] == "user").unwrap()["content"]
                .as_str()
                .unwrap();
            assert!(question.starts_with(QUESTION));
            let entries = question
                .split_once(NOTE)
                .unwrap()
                .1
                .lines()
                .collect::<Vec<_>>();
            assert_eq!(entries, ["- asked: Earlier task", expected.as_str()]);
            // The system instructions may name the edit fields. Their values stay private.
            let serialized = serde_json::to_string(&wire).unwrap();
            for hidden in [
                "private source",
                "old_value",
                "private replacement",
                "new_value",
                "private result",
            ] {
                assert!(!serialized.contains(hidden), "{hidden}");
            }
        }
    }
}

// Linux CPU run, Chat, task-edit/1/tx_14_0001. A later cut described the
// restoration notice as another instruction from the user.
#[test]
fn restored_workspace_notice_is_not_a_user_request() {
    let notice = crate::runtime::policy::RESTORED_WORKSPACE_NOTICE;
    let notes = removed_entries(&[
        message("user", "Repair the reader."),
        message("user", notice),
    ]);
    assert_eq!(notes, ["- asked: Repair the reader."]);
}
