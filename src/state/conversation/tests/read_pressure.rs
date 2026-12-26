//! The two auxiliary collections must fit beside the pages and the delivery ledger.
use super::reading::{Reader, next_cursor, payload};
use super::*;
use crate::api::client::ServerInfo;
use crate::state::conversation::old_reads::CLEARED;
use crate::state::conversation::results::NO_CHANGES;

const TWINS: &str = "same();\na\nb\nc\nd\nsame();\n";

fn other_files(reader: &mut Reader, indices: std::ops::RangeInclusive<usize>) {
    for index in indices {
        let path = format!("{index}.rs");
        std::fs::write(reader.dir.path().join(&path), TWINS).unwrap();
        reader.call(json!({"path":path, "limit":1})).unwrap();
    }
    reader.answered();
}

async fn no_references(reader: &Reader) {
    for wire in ApiClient::sent_messages(&reader.manager.api_messages).await {
        assert!(!serde_json::to_string(&wire).unwrap().contains(NO_CHANGES));
    }
}

/// This fixture has only native result blocks, no task document and no undo points.
fn check_charge(manager: &mut ConversationManager) {
    let mut history = 0;
    for message in &manager.api_messages {
        if let Content::Blocks(blocks) = &message.content {
            for block in blocks {
                if let ContentBlock::ToolResult { content, .. } = block {
                    history += content.capacity();
                }
            }
        }
    }
    let expected = history
        + manager.round.held()
        + manager.read_pages.known_bytes()
        + manager.tool_operator.reads().incomplete_stats().1;
    manager.kept.follow(0);
    let reserved = manager.tool_operator.memory().used();
    manager.count_results();
    assert_eq!(manager.tool_operator.memory().used() - reserved, expected);
}

fn cut(reader: &mut Reader) {
    let manager = &mut reader.manager;
    manager.refused_prompt = Some(manager.client.fixed_prompt_tokens() + manager.counted_history());
    assert!(manager.admit_request(0, 0).unwrap().cut.is_some());
}

#[tokio::test]
async fn distinct_files_revoke_proof_and_references_even_without_a_cut() {
    // A single accepted delivery would disambiguate this edit while the page is retained.
    let mut control = Reader::new("0.rs", TWINS);
    control.read(1, 1);
    control.answered();
    assert_eq!(control.edit("same();").unwrap(), 1);
    let mut reader = Reader::new("0.rs", TWINS);
    reader.manager.client.set_server_info(ServerInfo {
        n_ctx: 131_072,
        ..ServerInfo::default()
    });
    reader.ask(1);
    reader.read(1, 1);
    reader.answered();
    let again = reader.read(1, 1);
    assert!(reader.seen(&again).starts_with(NO_CHANGES));
    reader.answered();
    other_files(&mut reader, 1..=64);
    check_charge(&mut reader.manager);
    reader.refuses("same();");
    let files = &reader.manager.tool_operator;
    let (count, bytes) = files.reads().incomplete_stats();
    eprintln!("65 distinct files, incomplete peak {count} paths, {bytes} bytes");
    assert_eq!(count, 1);
    assert!(bytes > 0 && files.memory().used() >= bytes);
    let n = reader.manager.api_messages.len();
    assert_eq!(
        reader.manager.admit_request(0, 0).unwrap().cut,
        Some((n, n))
    );
    assert!(reader.manager.admit_request(0, 0).unwrap().cut.is_none());
    assert_eq!(reader.seen(&again), CLEARED);
    no_references(&reader).await;

    // Evict 65 different paths. No space to remember another one means no more edit proof.
    other_files(&mut reader, 65..=128);
    reader.path = "128.rs".into();
    reader.refuses("same();");
    let files = &reader.manager.tool_operator;
    let (count, bytes) = files.reads().incomplete_stats();
    eprintln!("129 distinct files, incomplete peak {count} paths, {bytes} bytes");
    assert_eq!(count, 64);
    assert!(bytes >= 64 * size_of::<std::path::PathBuf>() && files.memory().used() >= bytes);
}

#[tokio::test]
async fn the_sixty_fifth_repeat_shows_bytes_and_a_cut_drops_older_references() {
    let mut reader = Reader::new("file.rs", TWINS);
    reader.ask(1);
    reader.read(1, 1);
    reader.answered();
    for _ in 0..64 {
        let id = reader.read(1, 1);
        assert!(reader.seen(&id).starts_with(NO_CHANGES));
        reader.answered();
    }
    let last = reader.read(1, 1);
    assert_eq!(payload(&reader.seen(&last)), "same();\n");
    let manager = &mut reader.manager;
    check_charge(manager);
    let (count, bytes) = manager.read_pages.known_stats();
    eprintln!("65 repeat reads, known peak {count} references, {bytes} bytes");
    assert_eq!(count, 64);
    let charged = manager.read_pages.known_bytes();
    assert!(bytes >= charged + 64 * TWINS.len());
    assert!(manager.tool_operator.memory().used() >= bytes);
    cut(&mut reader);
    assert_eq!(payload(&reader.seen(&last)), "same();\n");
    assert_eq!(reader.manager.read_pages.known_bytes(), 0);
    no_references(&reader).await;
    reader.refuses("same();");
}

#[tokio::test]
async fn restoring_an_unanswered_reference_during_a_cut_can_evict_a_page() {
    let mut reader = Reader::new("0.rs", TWINS);
    reader.ask(1);
    reader.read(1, 1);
    reader.answered();
    other_files(&mut reader, 1..=63);
    let again = reader.read(1, 1);
    assert!(reader.seen(&again).starts_with(NO_CHANGES));
    assert_eq!(
        reader.manager.tool_operator.reads().incomplete_stats(),
        (0, 0)
    );
    cut(&mut reader);
    assert_eq!(payload(&reader.seen(&again)), "same();\n");
    let (count, bytes) = reader.manager.tool_operator.reads().incomplete_stats();
    assert_eq!(count, 1);
    assert!(bytes > 0);
    no_references(&reader).await;
    reader.answered();
    reader.refuses("same();");
}

#[test]
fn a_reference_consumes_its_cursor_on_delivery() {
    let mut reader = Reader::new("long.rs", &"x".repeat(7_000));
    let first = reader.read(1, 1);
    let again = reader.read(1, 1);
    let cursor = |id| json!({"cursor": next_cursor(&reader.seen(id)).unwrap()});
    let (first, again) = (cursor(&first), cursor(&again));
    reader.answered();
    reader.call(first).unwrap();
    reader.answered();
    let repeat = reader.call(again.clone()).unwrap();
    assert!(reader.seen(&repeat).starts_with(NO_CHANGES));
    reader.answered();
    let error = reader.call(again).unwrap_err().to_string();
    assert!(error.starts_with("cursor_replayed"), "{error}");
}

#[test]
fn an_evicted_cursor_with_a_recorded_result_is_expired() {
    use crate::runtime::task_document::PulseEntry;
    let mut reader = Reader::new("long.rs", &"x".repeat(7_000));
    reader.manager.ensure_task_doc();
    reader
        .manager
        .begin_turn_doc("read".into(), PulseToolPolicy::Default);
    let id = reader.read(1, 1);
    let output = reader.seen(&id);
    let cursor = next_cursor(&output).unwrap();
    let task = reader.manager.task_doc.as_mut().unwrap();
    task.active_pulse
        .as_mut()
        .unwrap()
        .entries
        .push(PulseEntry::ToolResult {
            step_id: 0,
            tool_call_id: id,
            tool_name: Some("read_file".into()),
            output,
            is_error: false,
        });
    reader.answered();
    other_files(&mut reader, 1..=64);
    let error = reader
        .call(json!({"cursor": cursor}))
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("cursor_expired"), "{error}");
}
