//! How much of what the tools read is kept in memory, for all conversations of the process
//! together. Room is taken before the memory is, and it is given back when its owner is dropped.
use anyhow::{Result, bail};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use tokio::sync::Semaphore;

const MOST_BYTES: usize = 64 * 1024 * 1024;
const MOST_WORKERS: u32 = 2;
/// The buffers of one worker: a piece of a file, the start of a small file and its hits.
pub(crate) const WORK: usize = 1024 * 1024;

#[derive(Debug)]
struct Budget {
    used: AtomicUsize,
    peak: AtomicUsize,
    most: usize,
}

/// The room for results and the workers that read. Copies are the same room.
#[derive(Debug, Clone)]
pub(crate) struct Memory {
    budget: Arc<Budget>,
    pub(crate) workers: Arc<Semaphore>,
    pub(crate) most_workers: u32,
}

static PROCESS: LazyLock<Memory> = LazyLock::new(|| {
    let wanted = std::env::var("VEX_READ_WORKERS").ok();
    Memory::new(MOST_BYTES, workers(wanted.as_deref()))
});

/// Never more than two, and one for a machine that has little room.
fn workers(wanted: Option<&str>) -> u32 {
    match wanted.map(str::trim) {
        Some("1") => 1,
        _ => MOST_WORKERS,
    }
}

impl Default for Memory {
    /// That of the process. The tests of this library run in one process and must not wait for each
    /// other, so there each operator has its own.
    fn default() -> Self {
        match cfg!(test) {
            true => Self::new(MOST_BYTES, MOST_WORKERS),
            false => PROCESS.clone(),
        }
    }
}

impl Memory {
    pub(crate) fn new(most: usize, workers: u32) -> Self {
        let used = AtomicUsize::new(0);
        Self {
            budget: Arc::new(Budget {
                used,
                most,
                peak: AtomicUsize::new(0),
            }),
            workers: Arc::new(Semaphore::new(workers as usize)),
            most_workers: workers,
        }
    }

    pub(crate) fn used(&self) -> usize {
        self.budget.used.load(Ordering::Acquire)
    }

    /// Process high-water mark. The sample driver starts a fresh client per pulse.
    pub(crate) fn peak(&self) -> usize {
        self.budget.peak.load(Ordering::Acquire)
    }

    pub(crate) fn free(&self) -> usize {
        self.budget.most.saturating_sub(self.used())
    }

    pub(crate) fn take(&self, bytes: usize) -> Result<Room> {
        let mut room = self.none();
        room.resize(bytes)?;
        Ok(room)
    }

    pub(crate) fn none(&self) -> Room {
        Room {
            budget: Arc::clone(&self.budget),
            bytes: 0,
        }
    }
}

/// A part of the budget. It has one owner.
#[derive(Debug)]
pub(crate) struct Room {
    budget: Arc<Budget>,
    bytes: usize,
}

impl Room {
    /// Less always works. More is refused when there is no room, and then nothing changes.
    pub(crate) fn resize(&mut self, bytes: usize) -> Result<()> {
        if bytes > self.bytes {
            let more = bytes - self.bytes;
            let most = self.budget.most;
            let used = &self.budget.used;
            let mut current = used.load(Ordering::Acquire);
            loop {
                let Some(next) = current.checked_add(more).filter(|n| *n <= most) else {
                    bail!(
                        "memory_full: the results that are kept leave no room for {bytes} bytes. Nothing was read or changed. Ask for less, or begin a new task."
                    );
                };
                match used.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire)
                {
                    Ok(_) => {
                        self.budget.peak.fetch_max(next, Ordering::Release);
                        break;
                    }
                    Err(actual) => current = actual,
                }
            }
            self.bytes = bytes;
        } else {
            self.follow(bytes);
        }
        Ok(())
    }

    pub(crate) fn grow(&mut self, more: usize) -> Result<()> {
        self.resize(self.bytes.saturating_add(more))
    }

    /// Counts what is there already. It can be more than the budget, and then nothing new fits.
    pub(crate) fn follow(&mut self, bytes: usize) {
        let used = &self.budget.used;
        if bytes >= self.bytes {
            let more = bytes - self.bytes;
            let previous = used.fetch_add(more, Ordering::AcqRel);
            self.budget
                .peak
                .fetch_max(previous + more, Ordering::Release);
        } else {
            used.fetch_sub(self.bytes - bytes, Ordering::AcqRel);
        }
        self.bytes = bytes;
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.follow(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_peak_includes_shared_and_followed_bytes_after_release() {
        let memory = Memory::new(100, 1);
        let mut one = memory.take(40).unwrap();
        let two = memory.clone().take(25).unwrap();
        assert!(one.resize(90).is_err());
        drop(two);
        assert_eq!(memory.peak(), 65);
        one.grow(40).unwrap();
        assert_eq!(memory.peak(), 80);
        one.follow(125);
        drop(one);
        assert_eq!(memory.used(), 0);
        assert_eq!(memory.peak(), 125);
        assert_eq!(Memory::new(100, 1).peak(), 0);
    }

    #[test]
    fn there_are_one_or_two_readers() {
        for (wanted, count) in [
            (None, 2),
            (Some("1"), 1),
            (Some(" 1 "), 1),
            (Some("2"), 2),
            (Some("9"), 2),
            (Some("0"), 2),
            (Some("x"), 2),
        ] {
            assert_eq!(workers(wanted), count, "{wanted:?}");
        }
    }

    #[test]
    fn the_retained_read_budget_is_64_mib() {
        let memory = Memory::default();
        let room = memory.take(64 * 1024 * 1024).unwrap();
        assert!(memory.take(1).is_err());
        drop(room);
        assert_eq!(memory.free(), 64 * 1024 * 1024);
    }

    #[test]
    fn room_is_taken_before_it_is_used_and_given_back_once() {
        let memory = Memory::new(100, 1);
        let mut one = memory.take(60).unwrap();
        let refused = memory.take(41).unwrap_err().to_string();
        assert!(refused.starts_with("memory_full:"), "{refused}");
        assert_eq!(memory.used(), 60, "a refusal takes nothing");
        assert!(one.resize(101).is_err());
        assert_eq!(memory.used(), 60);
        one.resize(10).unwrap();
        let two = memory.take(90).unwrap();
        assert_eq!(memory.free(), 0);
        drop(one);
        drop(two);
        assert_eq!(memory.used(), 0);
        let mut history = memory.none();
        history.follow(150);
        assert_eq!(memory.free(), 0);
        assert!(memory.take(1).is_err());
        drop(history);
        assert_eq!(memory.used(), 0);
    }

    #[test]
    fn many_threads_never_take_more_than_there_is() {
        let memory = Memory::new(1_000, 1);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for size in 1..2_000 {
                        let room = memory.take(size % 400);
                        assert!(memory.used() <= 1_000);
                        drop(room);
                    }
                });
            }
        });
        assert_eq!(memory.used(), 0);
    }
}
