//! The note about what was removed from the prompt.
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
    let read = |manager: &mut ConversationManager| {
        let input = serde_json::json!({ "path": "src/1.rs" });
        manager.format_tool_result_for_history("read_file", &input, &Ok("content".into()), true)
    };
    assert!(read(&mut manager).contains("content") && read(&mut manager).contains("No changes"));
    manager.admit_request(0, 0).unwrap();
    // The content left the prompt, so the next read has to bring it back.
    assert!(read(&mut manager).contains("Content for model context:"));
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
