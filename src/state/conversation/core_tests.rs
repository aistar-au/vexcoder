use super::super::excerpt::Excerpt;
use super::super::results::RoundResults;
use crate::types::Content;

/// The words in front of a result take their room from it, and the loss is told once.
#[test]
fn a_refusal_in_the_text_protocol_is_cut_once_with_its_prefix() {
    let reason = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let prefix = "tool_error read_file:\n";
    let mut round = RoundResults::new(false, 70);
    round.refuse("toolu_error_01".into(), "read_file", reason);
    let Content::Text(text) = round.message().content else {
        panic!("a text");
    };
    let room = 70 - prefix.len();
    let cut = Excerpt::of(reason, room).shown(room);
    assert_eq!(text, format!("{prefix}{cut}"));
    assert!(text.chars().count() <= 70 && text.contains(" chars omitted]..."));
}
