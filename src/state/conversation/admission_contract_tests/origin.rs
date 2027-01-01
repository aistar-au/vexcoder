use super::*;

// Recorded last_line run, task-edit/1/tx_10_0001. A check and its assertion are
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
