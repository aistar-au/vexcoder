use super::source::Version;
use std::path::{Path, PathBuf};

/// Lines of a file that the model was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocatedRead {
    pub(crate) path: PathBuf,
    pub(crate) start_line: usize,
    pub(crate) end_line: usize,
    /// The last line that is still in the prompt whole. The model may have seen the others.
    pub(crate) shown_until: usize,
    pub(crate) version: Version,
}

const MAX_PULSE_LEDGER_ENTRIES: usize = 64;

/// What one conversation read since its pulse began.
#[derive(Debug, Default)]
pub(crate) struct PulseLedger {
    entries: Vec<LocatedRead>,
    /// Files of which an entry had to go. What is left of them no longer tells every line seen.
    incomplete: Vec<PathBuf>,
}

impl PulseLedger {
    pub(crate) fn record(
        &mut self,
        path: PathBuf,
        start_line: usize,
        end_line: usize,
        version: Version,
    ) {
        let read = LocatedRead {
            path,
            start_line,
            end_line,
            shown_until: end_line,
            version,
        };
        // Other parts of the same text stay. What was read before a change says nothing any more.
        self.entries.retain(|entry| {
            entry.path != read.path || (entry.version == read.version && *entry != read)
        });
        self.entries.push(read);
        while self.entries.len() > MAX_PULSE_LEDGER_ENTRIES {
            let gone = self.entries.remove(0).path;
            if !self.incomplete.contains(&gone) {
                self.incomplete.push(gone);
            }
        }
    }

    /// The result with these lines now ends earlier.
    pub(crate) fn shorten(&mut self, path: &Path, lines: (usize, usize), shown_until: usize) {
        let same = |entry: &&mut LocatedRead| {
            entry.path == path && (entry.start_line, entry.end_line) == lines
        };
        for entry in self.entries.iter_mut().filter(same) {
            entry.shown_until = shown_until;
        }
    }

    /// Every part that was read of the file as it is now, the newest last. Nothing when a part is
    /// missing.
    pub(crate) fn reads(&self, path: &Path, now: &Version) -> Vec<LocatedRead> {
        if self.incomplete.iter().any(|gone| gone == path) {
            return Vec::new();
        }
        let reads = self.entries.iter();
        let reads = reads.filter(|entry| entry.path == path && entry.version == *now);
        reads.cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn version(text: &str) -> Version {
        Version::Bytes(Arc::from(text.as_bytes()))
    }

    #[test]
    fn a_read_counts_only_for_the_text_that_was_read() {
        let mut ledger = PulseLedger::default();
        let path = PathBuf::from("note.txt");
        ledger.record(path.clone(), 1, 3, version("alpha\n"));
        let hit = ledger.reads(&path, &version("alpha\n")).pop().unwrap();
        assert_eq!((hit.start_line, hit.end_line, hit.shown_until), (1, 3, 3));
        assert!(ledger.reads(&path, &version("bravo\n")).is_empty());
        assert!(
            ledger
                .reads(Path::new("other"), &version("alpha\n"))
                .is_empty()
        );
        // The first read of another text replaces those of the old one.
        ledger.record(path.clone(), 5, 5, version("bravo\n"));
        assert!(ledger.reads(&path, &version("alpha\n")).is_empty());
    }

    #[test]
    fn test_pulse_ledger_evicts_oldest_when_capped() {
        let mut ledger = PulseLedger::default();
        let path = |index: usize| PathBuf::from(format!("note-{index}.txt"));
        for index in 0..MAX_PULSE_LEDGER_ENTRIES + 4 {
            ledger.record(path(index), 1, 1, version("a"));
        }
        for index in 0..MAX_PULSE_LEDGER_ENTRIES + 4 {
            let kept = !ledger.reads(&path(index), &version("a")).is_empty();
            assert_eq!(kept, index >= 4, "{index}");
        }
    }
}
