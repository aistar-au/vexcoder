//! Reads that run at the same time: how many, in which order their results come, and what a worker
//! still holds when nobody waits for it.
use super::*;
use crate::state::conversation::core::CompletedToolCall;
use crate::tools::memory::{Memory, WORK};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

pub(super) const LONG: Duration = Duration::from_secs(20);

pub(super) fn conversation(
    memory: &Memory,
    files: &[(&str, &str)],
) -> (TempDir, ConversationManager) {
    let dir = TempDir::new().unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let mut tools = ToolOperator::new(dir.path().to_path_buf());
    tools.set_memory(memory.clone());
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    (dir, ConversationManager::new(client, tools))
}

fn reads(paths: &[&str]) -> Vec<ContentBlock> {
    let call = |(at, path): (usize, &&str)| ContentBlock::ToolUse {
        id: format!("call_{at}"),
        name: "read_file".into(),
        input: json!({ "path": path }),
        metadata: None,
    };
    paths.iter().enumerate().map(call).collect()
}

fn before_piece(manager: &mut ConversationManager, act: impl Fn(&str) + Send + Sync + 'static) {
    manager.tool_operator.before_piece = Some(Arc::new(act));
}

pub(super) fn until(done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LONG, "nothing happened");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// How many small files are being read. The last piece of such a file is the second.
#[derive(Default)]
struct Watch {
    seen: Mutex<HashMap<String, usize>>,
    now: AtomicUsize,
    peak: AtomicUsize,
}

impl Watch {
    fn piece(&self, path: &str) -> usize {
        let count = {
            let mut seen = self.seen.lock().unwrap();
            let count = seen.entry(path.into()).or_default();
            *count += 1;
            *count
        };
        if count % 2 == 1 {
            let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
        } else {
            self.now.fetch_sub(1, Ordering::SeqCst);
        }
        count
    }

    fn pieces(&self, path: &str) -> usize {
        *self.seen.lock().unwrap().get(path).unwrap_or(&0)
    }
}

pub(super) fn free(memory: &Memory) -> usize {
    memory.workers.available_permits()
}

fn texts(calls: &[CompletedToolCall]) -> Vec<String> {
    let text = |call: &CompletedToolCall| match (&call.result, &call.page) {
        (Ok(_), Some(page)) => page.text().split_once('\n').unwrap().1.to_string(),
        (result, _) => format!("{:#}", result.as_ref().unwrap_err()),
    };
    calls.iter().map(text).collect()
}

#[tokio::test]
async fn results_keep_the_order_of_the_calls_when_the_second_ends_first() {
    let memory = Memory::default();
    let files = [("a", "one\n"), ("b", "two\n"), ("c", "three\n")];
    let (_dir, mut manager) = conversation(&memory, &files);
    let watch = Arc::new(Watch::default());
    let seen = watch.clone();
    before_piece(&mut manager, move |path| {
        if seen.piece(path) == 1 && path == "a" {
            until(|| seen.pieces("b") == 2);
        }
    });
    let calls = reads(&["a", "b", "c", "c"]);
    let done = manager
        .execute_parallel_tool_round(&calls, LONG, true, None)
        .await;
    let ids: Vec<_> = done.iter().map(|call| call.id.as_str()).collect();
    assert_eq!(ids, ["call_0", "call_1", "call_2", "call_3"]);
    assert_eq!(texts(&done), ["one\n", "two\n", "three\n", "three\n"]);
    drop((done, manager));
    assert_eq!((free(&memory), memory.used()), (2, 0));
}

#[tokio::test]
async fn two_conversations_together_have_two_workers() {
    let memory = Memory::default();
    let files = [("a", "1\n"), ("b", "2\n"), ("c", "3\n")];
    let (_one, mut one) = conversation(&memory, &files);
    let (_two, mut two) = conversation(&memory, &files);
    let watch = Arc::new(Watch::default());
    for (name, manager) in [("one", &mut one), ("two", &mut two)] {
        let watch = watch.clone();
        before_piece(manager, move |path| {
            watch.piece(&format!("{name}/{path}"));
        });
    }
    let calls = reads(&["a", "b", "c"]);
    let (first, second) = tokio::join!(
        one.execute_parallel_tool_round(&calls, LONG, true, None),
        two.execute_parallel_tool_round(&calls, LONG, true, None),
    );
    assert_eq!(texts(&first), ["1\n", "2\n", "3\n"]);
    assert_eq!(texts(&second), ["1\n", "2\n", "3\n"]);
    assert_eq!(watch.peak.load(Ordering::SeqCst), 2);
}

// Observe the reservation at the instant the permit wakes a waiting reader.
#[tokio::test]
async fn a_waiting_reader_sees_only_the_bytes_kept_for_the_result() {
    use std::task::{Context, Wake, Waker};

    struct AtWake(Memory, AtomicUsize);
    impl Wake for AtWake {
        fn wake(self: Arc<Self>) {
            self.1.store(self.0.used(), Ordering::SeqCst);
        }
    }

    let memory = Memory::new(WORK + WORK / 2, 2);
    let (_dir, manager) = conversation(&memory, &[]);
    for retained in [None, Some(73)] {
        let running = manager.admit_now("read_file").unwrap();
        let seen = Arc::new(AtWake(memory.clone(), AtomicUsize::new(usize::MAX)));
        let waker = Waker::from(seen.clone());
        let mut waiting = std::pin::pin!(manager.admit("read_file", LONG));
        assert!(
            waiting
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
        assert_eq!(memory.used(), WORK);
        let result = retained.map(move |bytes| running.keep(bytes));
        assert_eq!(seen.1.load(Ordering::SeqCst), retained.unwrap_or(0));
        drop(waiting.await.unwrap().unwrap());
        assert_eq!(memory.used(), retained.unwrap_or(0));
        drop(result);
        assert_eq!((free(&memory), memory.used()), (2, 0));
    }
}

#[tokio::test]
async fn one_worker_runs_when_there_is_little_room_and_none_when_there_is_no_room() {
    let memory = Memory::new(WORK + WORK / 2, 2);
    let files = [("a", "1\n"), ("b", "2\n"), ("c", "3\n")];
    let (_one, mut one) = conversation(&memory, &files);
    let (_two, mut two) = conversation(&memory, &files);
    let watch = Arc::new(Watch::default());
    for (name, manager) in [("one", &mut one), ("two", &mut two)] {
        let watch = watch.clone();
        before_piece(manager, move |path| {
            watch.piece(&format!("{name}/{path}"));
        });
    }
    let calls = reads(&["a", "b", "c"]);
    let (first, second) = tokio::join!(
        one.execute_parallel_tool_round(&calls, LONG, true, None),
        two.execute_parallel_tool_round(&calls, LONG, true, None),
    );
    assert_eq!(texts(&first), ["1\n", "2\n", "3\n"]);
    assert_eq!(texts(&second), ["1\n", "2\n", "3\n"]);
    assert_eq!(watch.peak.load(Ordering::SeqCst), 1);

    let kept = memory.take(memory.free() - WORK / 2).unwrap();
    let done = one
        .execute_parallel_tool_round(&calls, LONG, true, None)
        .await;
    for text in texts(&done) {
        assert!(text.starts_with("memory_full:"), "{text}");
    }
    drop(kept);
    let done = one
        .execute_parallel_tool_round(&calls, LONG, true, None)
        .await;
    assert_eq!(texts(&done), ["1\n", "2\n", "3\n"]);
}

#[tokio::test]
async fn a_call_that_fails_changes_nothing_for_the_others() {
    let memory = Memory::default();
    let (_dir, mut manager) = conversation(&memory, &[("a", "1\n"), ("b", "2\n")]);
    let calls = reads(&["a", "../outside", "missing", "b"]);
    let done = manager
        .execute_parallel_tool_round(&calls, LONG, true, None)
        .await;
    let good: Vec<_> = done.iter().map(|call| call.result.is_ok()).collect();
    assert_eq!(good, [true, false, false, true]);
    assert_eq!(texts(&done)[3], "2\n");
}

/// The time is over, and the worker still has its thread, its place and its room.
#[tokio::test]
async fn a_late_worker_keeps_its_place_and_nothing_is_changed_beside_it() {
    let memory = Memory::default();
    let (dir, mut manager) = conversation(&memory, &[("a", "1\n")]);
    let go = Arc::new(AtomicBool::new(false));
    let wait = go.clone();
    before_piece(&mut manager, move |_| until(|| wait.load(Ordering::SeqCst)));
    let soon = Duration::from_millis(60);
    let calls = reads(&["a"]);
    let done = manager
        .execute_parallel_tool_round(&calls, soon, true, None)
        .await;
    assert!(texts(&done)[0].contains("timed out"), "{:?}", texts(&done));
    assert!(done[0].page.is_none());
    assert_eq!(free(&memory), 1);
    assert!(memory.used() >= WORK);

    let write = json!({ "path": "a", "content": "changed" });
    let refused = manager
        .execute_tool_with_timeout_with_updates("write_file", &write, soon, None)
        .await;
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("did not start"), "{refused}");
    let text = || std::fs::read_to_string(dir.path().join("a")).unwrap();
    assert_eq!(text(), "1\n");

    go.store(true, Ordering::SeqCst);
    manager
        .execute_tool_with_timeout_with_updates("write_file", &write, LONG, None)
        .await
        .unwrap();
    assert_eq!(text(), "changed");
    assert_eq!((free(&memory), memory.used()), (2, 0), "given back once");
}

#[tokio::test]
async fn a_cancel_stops_a_read_at_the_next_piece() {
    let memory = Memory::default();
    let long = "a line\n".repeat(400_000);
    let (_dir, mut manager) = conversation(&memory, &[("a", &long)]);
    let pieces = Arc::new(AtomicUsize::new(0));
    let (seen, cancel) = (pieces.clone(), manager.cancel.clone());
    before_piece(&mut manager, move |_| {
        if seen.fetch_add(1, Ordering::SeqCst) == 1 {
            cancel.cancel();
        }
    });
    let calls = reads(&["a"]);
    let done = manager
        .execute_parallel_tool_round(&calls, LONG, true, None)
        .await;
    assert!(done[0].page.is_none());
    assert!(texts(&done)[0].contains("the call was stopped"));
    assert!(pieces.load(Ordering::SeqCst) <= 6, "of 43 pieces");
    assert_eq!((free(&memory), memory.used()), (2, 0));
}

/// In the text protocol a result is text, and it takes the same room.
#[tokio::test]
async fn results_in_a_text_are_counted_too() {
    let memory = Memory::default();
    let (_dir, mut manager) = conversation(&memory, &[]);
    let result = format!("tool_result read_file:\n{}", "x".repeat(50_000));
    for (text, most) in [("a question".to_string(), 0), (result, 50_000)] {
        manager.api_messages.push(ApiMessage {
            role: "user".into(),
            content: Content::Text(text),
            cache_hint: None,
        });
        manager.count_results();
        assert!(memory.used() >= most && (most > 0 || memory.used() == 0));
    }
}
