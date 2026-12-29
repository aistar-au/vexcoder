//! Which bytes of which files the model was given. A worker writes nothing here. The conversation
//! offers a part when its result goes into the history, and the part counts only when an answer to
//! a request with it was accepted. When the result leaves the prompt, the part counts no more.
use super::source::Version;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// A part of a file in one result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Delivery {
    /// The call that returned it.
    pub(crate) call: String,
    pub(crate) path: PathBuf,
    pub(crate) version: Version,
    /// What the call returned. The model may have seen all of it at some time.
    pub(crate) lines: (usize, usize),
    /// The bytes that are in the prompt.
    pub(crate) shown: Range<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Offered,
    /// In this pulse.
    Accepted(u64),
    /// Not in the prompt any more. It still makes a text ambiguous.
    Gone,
}

#[derive(Debug, Clone)]
struct Entry {
    delivery: Delivery,
    state: State,
}

/// A part that was read, as an edit needs to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocatedRead {
    pub(crate) lines: (usize, usize),
    /// The bytes that this pulse was given and that are still in the prompt.
    pub(crate) shown: Option<Range<u64>>,
}

const MAX_PULSE_LEDGER_ENTRIES: usize = 64;

/// An uncertain directory move protects both trees. A read or directory
/// listing confirms just that path, leaving every other entry protected.
#[derive(Debug, Clone, Default)]
pub(super) struct Uncertain {
    ignores_case: bool,
    files: BTreeSet<PathBuf>,
    folders: BTreeSet<PathBuf>,
    confirmed: BTreeSet<PathBuf>,
}

impl Uncertain {
    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.folders.is_empty()
    }

    fn key(&self, path: &Path) -> PathBuf {
        if self.ignores_case
            && let Some(text) = path.to_str()
        {
            return PathBuf::from(text.to_lowercase());
        }
        path.to_owned()
    }

    fn in_folder(&self, path: &Path) -> bool {
        path.ancestors().any(|dir| self.folders.contains(dir))
    }

    pub(super) fn contains(&self, path: &Path) -> bool {
        let key = self.key(path);
        let path = key.as_path();
        self.files.contains(path) || (self.in_folder(path) && !self.confirmed.contains(path))
    }

    pub(super) fn below(&self, folder: &Path) -> Option<&Path> {
        let folder = self.key(folder);
        self.files.iter().chain(&self.folders).find_map(|path| {
            let relative = path.strip_prefix(&folder).ok()?;
            (!relative.as_os_str().is_empty() && self.contains(path)).then_some(relative)
        })
    }

    pub(super) fn remove(&mut self, path: &Path) {
        let key = self.key(path);
        let path = key.as_path();
        self.files.remove(path);
        if self.in_folder(path) {
            self.confirmed.insert(path.to_owned());
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PulseLedger {
    pub(super) uncertain: Uncertain,
    /// A range, empty file or missing file offered in this request.
    pub(super) confirmations: std::collections::BTreeMap<String, PathBuf>,
    pulse: u64,
    entries: Vec<Entry>,
    /// Files of which an entry had to go. What is left of them no longer tells every line seen.
    incomplete: Vec<PathBuf>,
    /// Losing a second path after this list fills could authorize an ambiguous edit.
    exhausted: bool,
    peak_bytes: usize,
}

impl PulseLedger {
    /// The ledger of the next pulse. What the last one was given may still be in the prompt, but
    /// it is no reason for an edit.
    pub(crate) fn next_pulse(&self) -> Self {
        let mut next = self.clone();
        next.pulse += 1;
        next.drop_offered();
        next.entries.retain(|entry| entry.state != State::Gone);
        next
    }

    /// The same call again replaces what it offered before.
    pub(crate) fn offer(&mut self, delivery: Delivery) {
        let state = State::Offered;
        let old = self.entries.iter_mut();
        let mut old = old.filter(|entry| entry.delivery.call == delivery.call);
        if let Some(old) = old.next() {
            *old = Entry { delivery, state };
            return;
        }
        self.entries.push(Entry { delivery, state });
        while self.entries.len() > MAX_PULSE_LEDGER_ENTRIES {
            let gone = self.entries.remove(0).delivery.path;
            if !self.incomplete.contains(&gone) {
                if self.incomplete.len() == MAX_PULSE_LEDGER_ENTRIES {
                    self.exhausted = true;
                } else {
                    self.incomplete.push(gone);
                    let paths: usize = self.incomplete.iter().map(PathBuf::capacity).sum();
                    let bytes = self.incomplete.capacity() * size_of::<PathBuf>() + paths;
                    self.peak_bytes = self.peak_bytes.max(bytes);
                }
            }
        }
    }

    /// An answer to a request with everything that was offered was accepted.
    pub(crate) fn accept(&mut self) {
        for path in std::mem::take(&mut self.confirmations).into_values() {
            self.uncertain.remove(&path);
        }
        for entry in &mut self.entries {
            if entry.state == State::Offered {
                if !entry.delivery.shown.is_empty() {
                    self.uncertain.remove(&entry.delivery.path);
                }
                entry.state = State::Accepted(self.pulse);
            }
        }
    }

    /// The request failed. Nobody knows what the model got, so the lines still count as seen.
    pub(crate) fn drop_offered(&mut self) {
        self.confirmations.clear();
        for entry in &mut self.entries {
            if entry.state == State::Offered {
                entry.state = State::Gone;
            }
        }
    }

    /// The result of this call is not in the prompt any more, or it is another text.
    pub(crate) fn revoke(&mut self, call: &str) {
        self.confirmations.remove(call);
        for entry in &mut self.entries {
            if entry.delivery.call == call {
                entry.state = State::Gone;
            }
        }
    }

    pub(super) fn mark_uncertain(&mut self, path: &Path, folder: bool, ignores_case: bool) {
        self.confirmations.clear();
        self.uncertain.ignores_case = ignores_case;
        let key = self.uncertain.key(path);
        if folder {
            self.uncertain.folders.insert(key.clone());
            self.uncertain.confirmed.retain(|p| !p.starts_with(&key));
            for entry in &mut self.entries {
                if entry.delivery.path.starts_with(path) {
                    entry.state = State::Gone;
                }
            }
        } else {
            self.invalidate(path);
            self.uncertain.files.insert(key);
        }
    }

    /// A local write invalidates proof even if the original bytes are restored.
    pub(crate) fn invalidate(&mut self, path: &Path) {
        for entry in &mut self.entries {
            if entry.delivery.path == path {
                entry.state = State::Gone;
            }
        }
    }

    /// The set grows until task reset. Reserve the peak even if a pulse clone uses less capacity.
    pub(crate) fn incomplete_stats(&self) -> (usize, usize) {
        (self.incomplete.len(), self.peak_bytes)
    }

    /// Another model has not got anything yet. The next accepted answer gives it all back.
    #[cfg(test)]
    pub(crate) fn offer_all_again(&mut self) {
        for entry in &mut self.entries {
            if entry.state == State::Accepted(self.pulse) {
                entry.state = State::Offered;
            }
        }
    }

    /// Every part that was read of the file as it is now. Nothing when a part is missing.
    pub(crate) fn reads(&self, path: &Path, now: &Version) -> Vec<LocatedRead> {
        if self.exhausted || self.incomplete.iter().any(|gone| gone == path) {
            return Vec::new();
        }
        let reads = self.entries.iter();
        let reads = reads.filter(|e| e.delivery.path == path && e.delivery.version == *now);
        let located = |entry: &Entry| {
            let now = entry.state == State::Accepted(self.pulse);
            LocatedRead {
                lines: entry.delivery.lines,
                shown: now.then(|| entry.delivery.shown.clone()),
            }
        };
        reads.map(located).collect()
    }

    /// This pulse was given these bytes already, in one piece, and they are in the prompt. What an
    /// earlier one was given gives no right to an edit, so it is given again.
    pub(crate) fn covering(
        &self,
        path: &Path,
        version: &Version,
        bytes: &Range<u64>,
    ) -> Option<&str> {
        if self.exhausted {
            return None;
        }
        self.entries
            .iter()
            .find(|Entry { delivery, state }| {
                *state == State::Accepted(self.pulse)
                    && delivery.path == path
                    && delivery.shown.start <= bytes.start
                    && bytes.end <= delivery.shown.end
                    && delivery.version == *version
            })
            .map(|entry| entry.delivery.call.as_str())
    }

    #[cfg(test)]
    fn has(&self, path: &Path, version: &Version, bytes: &Range<u64>) -> bool {
        self.covering(path, version, bytes).is_some()
    }

    /// The last part of this file that was read came from another text.
    pub(crate) fn changed(&self, path: &Path, now: &Version) -> bool {
        let last = self.entries.iter().rfind(|e| e.delivery.path == path);
        last.is_some_and(|entry| entry.delivery.version != *now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::of_bytes(text.as_bytes(), &Default::default())
    }

    fn part(call: &str, path: &str, text: &str, shown: Range<u64>) -> Delivery {
        Delivery {
            call: call.into(),
            path: path.into(),
            version: version(text),
            lines: (1, 3),
            shown,
        }
    }

    #[test]
    fn a_part_counts_from_the_accepted_answer_until_it_leaves_the_prompt() {
        let mut ledger = PulseLedger::default();
        let path = Path::new("a");
        let shown = |ledger: &PulseLedger| {
            let mut reads = ledger.reads(path, &version("alpha"));
            assert!(reads.len() <= 1);
            reads.pop().map(|read| read.shown)
        };
        ledger.offer(part("one", "a", "alpha", 0..5));
        assert_eq!(
            shown(&ledger),
            Some(None),
            "seen, and no reason for an edit"
        );
        // The prompt had less room.
        ledger.offer(part("one", "a", "alpha", 0..2));
        ledger.accept();
        assert_eq!(shown(&ledger), Some(Some(0..2)));
        assert!(ledger.has(path, &version("alpha"), &(0..2)));
        assert!(!ledger.has(path, &version("alpha"), &(0..3)));
        assert!(!ledger.has(path, &version("bravo"), &(0..2)));
        assert!(ledger.changed(path, &version("bravo")));
        assert!(ledger.reads(path, &version("bravo")).is_empty());
        assert!(ledger.reads(Path::new("b"), &version("alpha")).is_empty());

        ledger.offer_all_again();
        assert_eq!(shown(&ledger), Some(None));
        ledger.accept();
        assert_eq!(shown(&ledger.next_pulse()), Some(None), "another pulse");
        assert!(!ledger.next_pulse().has(path, &version("alpha"), &(0..2)));
        ledger.revoke("one");
        ledger.accept();
        assert_eq!(shown(&ledger), Some(None), "nothing brings it back");
    }

    #[test]
    fn a_request_that_failed_gives_no_reason_for_an_edit() {
        let mut ledger = PulseLedger::default();
        ledger.offer(part("one", "a", "alpha", 0..5));
        ledger.drop_offered();
        ledger.accept();
        let read = &ledger.reads(Path::new("a"), &version("alpha"))[0];
        assert_eq!(read.shown, None);
    }

    /// Two parts with the same lines are two parts.
    #[test]
    fn a_shorter_part_of_the_same_lines_changes_no_other_call() {
        let mut ledger = PulseLedger::default();
        ledger.offer(part("one", "a", "alpha", 0..5));
        ledger.offer(part("two", "a", "alpha", 0..5));
        ledger.offer(part("two", "a", "alpha", 0..1));
        ledger.accept();
        ledger.revoke("two");
        let reads = ledger.reads(Path::new("a"), &version("alpha"));
        let shown: Vec<_> = reads.into_iter().map(|read| read.shown).collect();
        assert_eq!(shown, [Some(0..5), None]);
    }

    #[test]
    fn four_consecutive_evictions_keep_every_newer_read() {
        let mut ledger = PulseLedger::default();
        for n in 0..MAX_PULSE_LEDGER_ENTRIES + 4 {
            let path = format!("file-{n}");
            ledger.offer(part(&n.to_string(), &path, "a", 0..1));
        }
        ledger.accept();
        for n in 0..MAX_PULSE_LEDGER_ENTRIES + 4 {
            let path = format!("file-{n}");
            let reads = ledger.reads(Path::new(&path), &version("a"));
            assert_eq!(reads.len(), usize::from(n >= 4), "{path}");
        }
    }

    #[test]
    fn test_pulse_ledger_evicts_oldest_when_capped() {
        let mut ledger = PulseLedger::default();
        for index in 0..MAX_PULSE_LEDGER_ENTRIES + 1 {
            let path = if index < 2 {
                "twice".into()
            } else {
                format!("{index}")
            };
            ledger.offer(part(&index.to_string(), &path, "a", 0..1));
        }
        ledger.accept();
        // One of the two is gone, so the other does not tell every line that was seen.
        assert!(ledger.reads(Path::new("twice"), &version("a")).is_empty());
        for index in 2..MAX_PULSE_LEDGER_ENTRIES + 1 {
            let path = index.to_string();
            assert_eq!(ledger.reads(Path::new(&path), &version("a")).len(), 1);
        }
    }

    #[test]
    fn the_auxiliary_set_is_bounded_and_cannot_restore_proof_on_overflow() {
        let mut ledger = PulseLedger::default();
        let limit = MAX_PULSE_LEDGER_ENTRIES;
        for n in 0..=limit {
            ledger.offer(part(&n.to_string(), &format!("file-{n}"), "a", 0..1));
        }
        ledger.accept();
        let (count, bytes) = ledger.incomplete_stats();
        assert_eq!(count, 1);
        assert!(bytes >= size_of::<PathBuf>() + "file-0".len());
        assert!(ledger.reads(Path::new("file-0"), &version("a")).is_empty());
        for n in limit + 1..=limit * 2 {
            ledger.offer(part(&n.to_string(), &format!("file-{n}"), "a", 0..1));
        }
        ledger.accept();
        let (count, bytes) = ledger.incomplete_stats();
        assert_eq!(count, limit);
        assert!(bytes >= limit * size_of::<PathBuf>());
        let last = format!("file-{}", 2 * limit);
        assert!(ledger.reads(Path::new(&last), &version("a")).is_empty());
        assert!(!ledger.has(Path::new(&last), &version("a"), &(0..1)));
        assert_eq!(ledger.next_pulse().incomplete_stats().0, limit);
    }
}
