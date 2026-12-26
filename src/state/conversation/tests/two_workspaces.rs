//! Two conversations in two workspaces read at the same moment, and one of them is stopped, is out
//! of time or ends late. Every name, call and range is the same in both. Only the files differ.
use super::two_readers::{LONG, conversation, free, until};
use super::*;
use crate::runtime::json_handoff::RuntimeSignal;
use crate::state::conversation::core::CompletedToolCall;
use crate::state::conversation::results::RoundResults;
use crate::tools::memory::Memory;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The line to change is there twice, so only a delivered read tells which one is meant.
const TWINS: &str = "same();\n1\n2\n3\n4\n5\nsame();\n";

fn read(id: &str, path: &str) -> ContentBlock {
    ContentBlock::ToolUse {
        id: id.into(),
        name: "read_file".into(),
        input: json!({ "path": path, "offset": 7, "limit": 1 }),
        metadata: None,
    }
}

/// Puts the results into the prompt, and the model answers. Gives the signals.
fn deliver(
    manager: &mut ConversationManager,
    calls: Vec<ContentBlock>,
    done: Vec<CompletedToolCall>,
) -> Vec<RuntimeSignal> {
    let (sender, mut updates) = mpsc::unbounded_channel();
    let mut round = RoundResults::new(true, 2_000);
    for call in done {
        manager.complete_call(call, &mut round, Some(&sender));
    }
    manager.api_messages.push(ApiMessage {
        role: "assistant".into(),
        content: Content::Blocks(calls),
        cache_hint: None,
    });
    manager.api_messages.push(round.message());
    manager.round = round;
    manager.accept_results();
    drop(sender);
    let mut signals = Vec::new();
    while let Ok(update) = updates.try_recv() {
        if let ConversationStreamUpdate::BlockStart {
            block:
                crate::state::StreamBlock::ToolResult {
                    tool_call_id,
                    output,
                    is_error,
                    evidence,
                },
            ..
        } = update
        {
            signals.push(manager.tool_result_signal(
                &tool_call_id,
                None,
                output,
                is_error,
                crate::runtime::timestamp::UtcTimestamp::now(),
                evidence,
            ));
        }
    }
    signals
}

fn text(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join("a")).unwrap()
}

fn edit(manager: &ConversationManager) -> Result<usize> {
    manager.tool_operator.edit_file_at("a", "same();", "new();")
}

#[tokio::test]
async fn a_stop_in_one_workspace_leaves_the_read_of_the_other() {
    let memory = Memory::default();
    let (one_dir, mut one) = conversation(&memory, &[("a", TWINS)]);
    let (two_dir, mut two) = conversation(&memory, &[("a", TWINS)]);
    let both = Arc::new(Barrier::new(2));
    let stop = one.cancel.clone();
    for (manager, stop) in [(&mut one, Some(stop)), (&mut two, None)] {
        let (both, first) = (both.clone(), AtomicBool::new(true));
        manager.tool_operator.before_piece = Some(Arc::new(move |_| {
            // Both readers are in their file now, and only then one of them is stopped.
            if first.swap(false, Ordering::SeqCst) {
                both.wait();
                if let Some(stop) = &stop {
                    stop.cancel();
                }
                both.wait();
            }
        }));
    }
    let calls = || vec![read("call", "a")];
    let (of_one, of_two) = (calls(), calls());
    let (first, second) = tokio::join!(
        one.parallel_reads(&of_one, LONG),
        two.parallel_reads(&of_two, LONG),
    );
    assert!(first[0].result.is_err() && first[0].page.is_none());
    assert!(second[0].page.is_some());
    deliver(&mut one, of_one, first);
    deliver(&mut two, of_two, second);
    assert!(edit(&one).is_err());
    assert_eq!(edit(&two).unwrap(), 7);
    assert_eq!(text(&one_dir), TWINS);
    assert_eq!(text(&two_dir), "same();\n1\n2\n3\n4\n5\nnew();\n");
    assert_eq!(free(&memory), 2);
}

/// The worker of a call that is out of time ends after its pulse and after the next request.
#[tokio::test]
async fn a_worker_that_ends_late_gives_nobody_a_place_to_edit() {
    let memory = Memory::default();
    let (one_dir, mut one) = conversation(&memory, &[("a", TWINS)]);
    let (_two_dir, mut two) = conversation(&memory, &[("a", TWINS)]);
    let (go, pieces) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    );
    let (wait, seen) = (go.clone(), pieces.clone());
    one.tool_operator.before_piece = Some(Arc::new(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
        until(|| wait.load(Ordering::SeqCst));
    }));
    let calls = || vec![read("call", "a")];
    let soon = Duration::from_millis(60);
    let (of_one, of_two) = (calls(), calls());
    let (first, second) = tokio::join!(
        one.parallel_reads(&of_one, soon),
        two.parallel_reads(&of_two, LONG),
    );
    assert_eq!(pieces.load(Ordering::SeqCst), 1);
    deliver(&mut one, of_one, first);
    deliver(&mut two, of_two, second);
    go.store(true, Ordering::SeqCst);
    until(|| free(&memory) == 2);
    one.accept_results();
    assert!(edit(&one).is_err());
    assert_eq!(text(&one_dir), TWINS);
    assert_eq!(edit(&two).unwrap(), 7);
}

/// One end for each call, in the order of the calls, whatever became of it.
#[tokio::test]
async fn every_call_has_one_end() {
    let memory = Memory::default();
    let (_dir, mut manager) = conversation(&memory, &[("a", TWINS), ("slow", TWINS)]);
    let go = Arc::new(AtomicBool::new(false));
    let wait = go.clone();
    manager.tool_operator.before_piece = Some(Arc::new(move |path| {
        if path == "slow" {
            until(|| wait.load(Ordering::SeqCst));
        }
    }));
    let calls = vec![
        read("late", "slow"),
        read("good", "a"),
        read("outside", "../a"),
        read("missing", "b"),
        read("again", "a"),
    ];
    let soon = Duration::from_millis(400);
    let done = manager.parallel_reads(&calls, soon).await;
    go.store(true, Ordering::SeqCst);
    let signals = deliver(&mut manager, calls, done);
    let ended = |signal: &RuntimeSignal| match signal {
        RuntimeSignal::ToolCallCompleted { tool_call_id, .. }
        | RuntimeSignal::ToolCallFailed { tool_call_id, .. } => Some(tool_call_id.clone()),
        _ => None,
    };
    let ends: Vec<_> = signals.iter().filter_map(ended).collect();
    assert_eq!(ends, ["late", "good", "outside", "missing", "again"]);
    until(|| free(&memory) == 2);
}

#[tokio::test]
async fn simultaneous_readers_in_one_workspace_keep_separate_edit_proof() {
    use crate::test_support::git::{init_repo, run};
    let memory = Memory::default();
    let (dir, mut first) = conversation(&memory, &[("a", TWINS)]);
    let root = dir.path();
    init_repo(root);
    run(root, &["add", "--", "a"]);
    run(root, &["commit", "-m", "repeated lines"]);
    let snapshot = || {
        [".git/index", ".git/HEAD", ".git/refs/heads/main"]
            .map(|p| std::fs::read(root.join(p)).unwrap())
    };
    let before = snapshot();
    let mode = || std::fs::metadata(root.join("a")).unwrap().permissions();
    let original = mode();
    let mut tools = ToolOperator::new(root.to_owned());
    tools.set_memory(memory.clone());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))).with_read_profile(
        crate::config::ReadProfile {
            targeted: true,
            ..Default::default()
        },
    );
    let mut second = ConversationManager::new(client, tools);
    let a = vec![read("id", "a")];
    let mut b = a.clone();
    if let ContentBlock::ToolUse { input, .. } = &mut b[0] {
        input["offset"] = json!(1);
    }
    let (one, two) = tokio::join!(
        first.parallel_reads(&a, LONG),
        second.parallel_reads(&b, LONG)
    );
    assert!(one[0].page.is_some() && two[0].page.is_some());
    deliver(&mut first, a, one);
    deliver(&mut second, b, two);
    first.tool_operator.begin_pulse();
    assert!(
        edit(&first)
            .unwrap_err()
            .to_string()
            .contains("must be unique")
    );
    assert_eq!(text(&dir), TWINS);
    assert_eq!(snapshot(), before);
    assert_eq!(mode(), original);
    assert_eq!(edit(&second).unwrap(), 1);
    assert_eq!(text(&dir), "new();\n1\n2\n3\n4\n5\nsame();\n");
    assert_eq!(snapshot(), before);
    assert_eq!(mode(), original);
}
