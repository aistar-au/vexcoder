use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileFingerprint {
    pub(crate) len: u64,
    pub(crate) modified: SystemTime,
}

/// Lines of a file that the model was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocatedRead {
    pub(crate) path: PathBuf,
    pub(crate) start_line: usize,
    pub(crate) end_line: usize,
    /// The last line that is still in the prompt whole. The model may have seen the others.
    pub(crate) shown_until: usize,
    pub(crate) fingerprint: FileFingerprint,
}

const MAX_PULSE_LEDGER_ENTRIES: usize = 64;

/// What one conversation read since its pulse began.
#[derive(Debug, Default)]
pub(crate) struct PulseLedger {
    entries: Vec<LocatedRead>,
    /// Files of which an entry had to go. What is left of them no longer tells every line seen.
    incomplete: Vec<PathBuf>,
}

pub(crate) fn file_fingerprint(path: &Path) -> Result<FileFingerprint> {
    let metadata = std::fs::metadata(path)
        .with_context(|| format!("Failed to read metadata for {}", path.display()))?;
    let modified = metadata
        .modified()
        .with_context(|| format!("Failed to read modified time for {}", path.display()))?;

    Ok(FileFingerprint {
        len: metadata.len(),
        modified,
    })
}

impl PulseLedger {
    pub(crate) fn record(
        &mut self,
        path: PathBuf,
        start_line: usize,
        end_line: usize,
        fingerprint: FileFingerprint,
    ) {
        let read = LocatedRead {
            path,
            start_line,
            end_line,
            shown_until: end_line,
            fingerprint,
        };
        // Other parts of the same text stay. What was read before a change says nothing any more.
        self.entries.retain(|entry| {
            entry.path != read.path || (entry.fingerprint == fingerprint && *entry != read)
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

    /// Every part of the file that was read since its last change, the newest last. Nothing when
    /// a part is missing.
    pub(crate) fn reads(&self, path: &Path) -> Vec<LocatedRead> {
        let Ok(current) = file_fingerprint(path) else {
            return Vec::new();
        };
        if self.incomplete.iter().any(|gone| gone == path) {
            return Vec::new();
        }
        let reads = self.entries.iter();
        let reads = reads.filter(|entry| entry.path == path && entry.fingerprint == current);
        reads.cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_PULSE_LEDGER_ENTRIES, PulseLedger, file_fingerprint};
    use filetime::{FileTime, set_file_mtime};
    use std::fs;

    #[test]
    fn test_pulse_ledger_records_and_finds_matching_fingerprint() {
        let mut ledger = PulseLedger::default();
        let workspace = tempfile::tempdir().expect("tempdir");
        let path = workspace.path().join("note.txt");
        fs::write(&path, "alpha\nbravo\ncharlie\n").expect("write file");
        let fingerprint = file_fingerprint(&path).expect("fingerprint");
        ledger.record(path.clone(), 1, 3, fingerprint);

        let hit = ledger
            .reads(&path)
            .pop()
            .expect("ledger should remember the read");
        assert_eq!(hit.start_line, 1);
        assert_eq!(hit.end_line, 3);
        assert_eq!(hit.fingerprint, fingerprint);
    }

    #[test]
    fn test_pulse_ledger_misses_after_file_mutates() {
        let mut ledger = PulseLedger::default();
        let workspace = tempfile::tempdir().expect("tempdir");
        let path = workspace.path().join("note.txt");
        fs::write(&path, "alpha\n").expect("write original");
        set_file_mtime(&path, FileTime::from_unix_time(1, 0)).expect("set initial mtime");
        let fingerprint = file_fingerprint(&path).expect("fingerprint");
        ledger.record(path.clone(), 1, 1, fingerprint);

        fs::write(&path, "alpha changed\n").expect("mutate file");
        set_file_mtime(&path, FileTime::from_unix_time(2, 0)).expect("bump mtime");

        assert!(
            ledger.reads(&path).pop().is_none(),
            "ledger must miss when the file fingerprint no longer matches"
        );
    }

    #[test]
    fn test_pulse_ledger_evicts_oldest_when_capped() {
        let mut ledger = PulseLedger::default();
        let workspace = tempfile::tempdir().expect("tempdir");

        let mut paths = Vec::new();
        for index in 0..(MAX_PULSE_LEDGER_ENTRIES + 4) {
            let name = format!("note-{index}.txt");
            let path = workspace.path().join(&name);
            fs::write(&path, format!("line {index}\n")).expect("write fixture");
            let fingerprint = file_fingerprint(&path).expect("fingerprint");
            ledger.record(path.clone(), 1, 1, fingerprint);
            paths.push(path);
        }

        for evicted in &paths[..4] {
            assert!(
                ledger.reads(evicted).pop().is_none(),
                "the oldest entries must be evicted once the ledger exceeds its cap"
            );
        }
        let kept = paths.last().expect("at least one entry recorded");
        assert!(
            ledger.reads(kept).pop().is_some(),
            "the most recent entry must remain after eviction"
        );
    }
}
