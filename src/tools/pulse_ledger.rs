use super::ToolOperator;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileFingerprint {
    pub(crate) len: u64,
    pub(crate) modified: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocatedRead {
    pub(crate) path: PathBuf,
    pub(crate) start_line: usize,
    pub(crate) end_line: usize,
    pub(crate) fingerprint: FileFingerprint,
}

const MAX_PULSE_LEDGER_ENTRIES: usize = 64;

#[derive(Debug, Default)]
pub(crate) struct PulseLedger {
    entries: Vec<LocatedRead>,
    writes: BTreeMap<String, Receipt>,
    retry_reads: Option<BTreeMap<PathBuf, (usize, FileFingerprint)>>,
    pub(crate) denied_call: Option<String>,
    pub(crate) round_limit: Option<u32>,
}

// Write receipts are scoped to the driving task. They never populate the
// process read cache or authorize a subsequent edit.
#[derive(Debug)]
pub(crate) struct ApprovedWrite {
    path: String,
    before: Option<String>,
    before_identity: Option<Identity>,
    intended: Option<String>,
}

#[derive(Debug)]
struct Receipt {
    call: String,
    original: Option<String>,
    expected: Option<String>,
    identity: Option<Identity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Identity {
    canonical: PathBuf,
    fingerprint: FileFingerprint,
    #[cfg(unix)]
    device_and_inode: (u64, u64),
    #[cfg(windows)]
    volume_and_index: (u64, u64),
}

#[derive(Debug, thiserror::Error)]
#[error("File changed after approval: {0}")]
pub(crate) struct WriteConflict(String);

impl ApprovedWrite {
    pub(crate) fn proposed_change(&self) -> (&str, Option<&str>, Option<&str>) {
        (&self.path, self.before.as_deref(), self.intended.as_deref())
    }

    pub(crate) fn aliases(&self, op: &ToolOperator, path: &str) -> Result<bool> {
        let Some(before) = &self.before_identity else {
            return Ok(false);
        };
        let Some(other) = identity(op, path)? else {
            return Ok(false);
        };
        #[cfg(unix)]
        if before.device_and_inode == other.device_and_inode {
            return Ok(true);
        }
        #[cfg(windows)]
        if before.volume_and_index == other.volume_and_index {
            return Ok(true);
        }
        Ok(before.canonical == other.canonical)
    }

    pub(crate) fn recheck(&self, op: &ToolOperator) -> Result<()> {
        let conflict = || WriteConflict(self.path.clone());
        anyhow::ensure!(
            identity(op, &self.path).with_context(conflict)? == self.before_identity
                && op.read_file_if_exists(&self.path).with_context(conflict)? == self.before,
            conflict()
        );
        Ok(())
    }
}

fn identity(op: &ToolOperator, path: &str) -> Result<Option<Identity>> {
    let Some(file) = op.existing_path(path)? else {
        return Ok(None);
    };
    let canonical = std::fs::canonicalize(&file)?;
    anyhow::ensure!(
        canonical == op.working_dir().canonicalize()?.join(path),
        "Unstable write path {path}"
    );
    let handle = std::fs::File::open(file)?;
    let metadata = handle.metadata()?;
    Ok(Some(Identity {
        canonical,
        fingerprint: FileFingerprint {
            len: metadata.len(),
            modified: metadata.modified()?,
        },
        #[cfg(unix)]
        device_and_inode: {
            use std::os::unix::fs::MetadataExt;
            (metadata.dev(), metadata.ino())
        },
        #[cfg(windows)]
        volume_and_index: {
            // An open destination can prevent an approved replacement on Windows.
            let info = winapi_util::file::information(&handle)?;
            (info.volume_serial_number(), info.file_index())
        },
    }))
}

impl PulseLedger {
    pub(crate) fn begin_retry(&mut self) {
        self.retry_reads = Some(BTreeMap::new());
    }

    pub(crate) fn retrying(&self) -> bool {
        self.retry_reads.is_some()
    }

    pub(crate) fn revision(&self) -> u128 {
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        for (path, receipt) in &self.writes {
            hash.update(path.as_bytes());
            hash.update(&[0]);
            if let Some(expected) = &receipt.expected {
                hash.update(&[1]);
                hash.update(expected.as_bytes());
            }
            hash.update(&[0]);
        }
        hash.digest128()
    }

    pub(crate) fn delivered_read(
        &mut self,
        op: &ToolOperator,
        round: usize,
        input: &serde_json::Value,
        output: &str,
    ) {
        if let Some(reads) = &mut self.retry_reads
            && let Some(path) = input["path"].as_str()
            && let Ok(Some(file)) = op.existing_path(path)
            && !output.is_empty()
            && !output.starts_with("(file has ")
            && input["limit"].as_u64() != Some(0)
            && let Ok(stamp) = file_fingerprint(&file)
        {
            reads.insert(file, (round, stamp));
        }
    }

    pub(crate) fn retry_guard(
        &self,
        op: &ToolOperator,
        round: usize,
        name: &str,
        input: &serde_json::Value,
    ) -> Option<String> {
        let reads = self.retry_reads.as_ref()?;
        let keys: &[&str] = match name {
            "edit_file" | "apply_patch" | "write_file" => &["path"],
            "rename_file" => &["old_path", "new_path"],
            _ => return None,
        };
        for key in keys {
            let path = input[key].as_str()?;
            if let Ok(Some(file)) = op.existing_path(path)
                && !reads.get(&file).is_some_and(|(seen, stamp)| {
                    *seen < round && file_fingerprint(&file).ok() == Some(*stamp)
                })
            {
                return Some(format!("Read {path} with read_file before editing."));
            }
        }
        None
    }

    pub(crate) fn proposal(
        op: &ToolOperator,
        name: &str,
        input: &serde_json::Value,
    ) -> Result<Vec<ApprovedWrite>> {
        let field = |key: &str| input[key].as_str().context("Missing approved field");
        let load = |path: &str| -> Result<ApprovedWrite> {
            Ok(ApprovedWrite {
                before_identity: identity(op, path)?,
                path: path.into(),
                before: op.read_file_if_exists(path)?,
                intended: None,
            })
        };
        if name == "rename_file" {
            let from = load(field("old_path")?)?;
            let mut to = load(field("new_path")?)?;
            to.intended = from.before.clone();
            return Ok(vec![from, to]);
        }
        if !matches!(name, "apply_patch" | "write_file" | "edit_file") {
            return Ok(Vec::new());
        }
        let mut write = load(field("path")?)?;
        write.intended = Some(if name == "edit_file" {
            op.edited_content(
                &write.path,
                write.before.as_deref().context("Missing edit file")?,
                field("old_str")?,
                field("new_str")?,
            )?
        } else {
            field("content")?.to_owned()
        });
        Ok(vec![write])
    }

    pub(crate) fn check_before_dispatch(
        &self,
        op: &ToolOperator,
        writes: &[ApprovedWrite],
    ) -> Result<()> {
        for write in writes {
            let path = &write.path;
            anyhow::ensure!(
                op.read_file_if_exists(path)? == write.before
                    && identity(op, path)? == write.before_identity,
                "File changed during approval: {path}"
            );
            if let Some(prior) = self.writes.get(path) {
                anyhow::ensure!(
                    prior.expected == write.before && write.before_identity == prior.identity,
                    "Stale write to {path}"
                );
            }
        }
        Ok(())
    }

    pub(crate) fn command_snapshot(
        &self,
        op: &ToolOperator,
        baseline: &BTreeMap<String, String>,
    ) -> Result<Vec<ApprovedWrite>> {
        self.readback(op.working_dir(), baseline)?;
        let mut files = Vec::new();
        for path in self
            .writes
            .keys()
            .chain(baseline.keys().filter(|p| !self.writes.contains_key(*p)))
        {
            let (before, before_identity) = match self.writes.get(path) {
                Some(receipt) => (receipt.expected.clone(), receipt.identity.clone()),
                None => (baseline.get(path).cloned(), identity(op, path)?),
            };
            files.push(ApprovedWrite {
                path: path.clone(),
                before,
                before_identity,
                intended: None,
            });
        }
        Ok(files)
    }

    pub(crate) fn command_changes(
        &self,
        op: &ToolOperator,
        files: Vec<ApprovedWrite>,
    ) -> Result<Vec<ApprovedWrite>> {
        let mut changes = Vec::new();
        for mut file in files {
            file.intended = op.read_file_if_exists(&file.path)?;
            let after = identity(op, &file.path)?;
            if file.intended != file.before
                || (self.writes.contains_key(&file.path) && after != file.before_identity)
            {
                changes.push(file);
            }
        }
        Ok(changes)
    }

    pub(crate) fn record(
        &mut self,
        op: &ToolOperator,
        call: &str,
        writes: Vec<ApprovedWrite>,
    ) -> Result<()> {
        for write in writes {
            let original = if let Some(previous) = self.writes.remove(&write.path) {
                anyhow::ensure!(
                    previous.expected == write.before,
                    "Stale edit for {}",
                    write.path
                );
                previous.original
            } else {
                write.before
            };
            let receipt = Receipt {
                call: call.to_owned(),
                original,
                expected: write.intended,
                identity: identity(op, &write.path)?,
            };
            self.writes.insert(write.path, receipt);
        }
        Ok(())
    }

    pub(crate) fn current<'a>(&'a self, path: &str, original: &'a str) -> &'a str {
        self.writes.get(path).map_or(original, |receipt| {
            receipt.expected.as_deref().unwrap_or_default()
        })
    }

    pub(crate) fn readback(
        &self,
        root: &Path,
        baseline: &BTreeMap<String, String>,
    ) -> Result<bool> {
        let op = ToolOperator::new(root.into());
        let mut changed = false;
        for (path, receipt) in &self.writes {
            let actual = op.read_file_if_exists(path)?;
            anyhow::ensure!(
                actual == receipt.expected && identity(&op, path)? == receipt.identity,
                "Readback mismatch for {path} after {}",
                receipt.call
            );
            if !baseline.is_empty() {
                anyhow::ensure!(
                    baseline.get(path) == receipt.original.as_ref() && baseline.contains_key(path),
                    "Unexpected or stale edit to {path}"
                );
            }
            changed |= actual != receipt.original;
        }
        for (path, original) in baseline {
            if !self.writes.contains_key(path) {
                anyhow::ensure!(
                    op.read_file(path)? == *original,
                    "Unrecorded change to {path}"
                );
            }
        }
        Ok(changed)
    }
}

fn global_pulse_ledger() -> &'static Mutex<PulseLedger> {
    static PULSE_LEDGER: OnceLock<Mutex<PulseLedger>> = OnceLock::new();
    PULSE_LEDGER.get_or_init(|| Mutex::new(PulseLedger::default()))
}

#[cfg(test)]
static PULSE_LEDGER_TEST_LOCK: Mutex<()> = Mutex::new(());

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

pub(crate) fn record_pulse_read(
    path: PathBuf,
    start_line: usize,
    end_line: usize,
    fingerprint: FileFingerprint,
) {
    let mut ledger = global_pulse_ledger()
        .lock()
        .expect("pulse ledger mutex poisoned");
    ledger.entries.retain(|entry| entry.path != path);
    ledger.entries.push(LocatedRead {
        path,
        start_line,
        end_line,
        fingerprint,
    });
    while ledger.entries.len() > MAX_PULSE_LEDGER_ENTRIES {
        ledger.entries.remove(0);
    }
}

pub(crate) fn find_pulse_read(path: &Path) -> Option<LocatedRead> {
    let current = file_fingerprint(path).ok()?;
    let ledger = global_pulse_ledger()
        .lock()
        .expect("pulse ledger mutex poisoned");
    ledger
        .entries
        .iter()
        .rev()
        .find(|entry| entry.path == path && entry.fingerprint == current)
        .cloned()
}

pub(crate) fn clear_pulse_ledger() {
    let mut ledger = global_pulse_ledger()
        .lock()
        .expect("pulse ledger mutex poisoned");
    ledger.entries.clear();
}

#[cfg(test)]
pub(crate) fn lock_pulse_ledger_for_tests() -> std::sync::MutexGuard<'static, ()> {
    PULSE_LEDGER_TEST_LOCK
        .lock()
        .expect("pulse ledger test mutex poisoned")
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_PULSE_LEDGER_ENTRIES, clear_pulse_ledger, file_fingerprint, find_pulse_read,
        lock_pulse_ledger_for_tests, record_pulse_read,
    };
    use filetime::{FileTime, set_file_mtime};
    use std::fs;

    #[test]
    fn test_pulse_ledger_records_and_finds_matching_fingerprint() {
        let _lock = lock_pulse_ledger_for_tests();
        clear_pulse_ledger();
        let workspace = tempfile::tempdir().expect("tempdir");
        let path = workspace.path().join("note.txt");
        fs::write(&path, "alpha\nbravo\ncharlie\n").expect("write file");
        let fingerprint = file_fingerprint(&path).expect("fingerprint");
        record_pulse_read(path.clone(), 1, 3, fingerprint);

        let hit = find_pulse_read(&path).expect("ledger should remember the read");
        assert_eq!(hit.start_line, 1);
        assert_eq!(hit.end_line, 3);
        assert_eq!(hit.fingerprint, fingerprint);
        clear_pulse_ledger();
    }

    #[test]
    fn test_pulse_ledger_misses_after_file_mutates() {
        let _lock = lock_pulse_ledger_for_tests();
        clear_pulse_ledger();
        let workspace = tempfile::tempdir().expect("tempdir");
        let path = workspace.path().join("note.txt");
        fs::write(&path, "alpha\n").expect("write original");
        set_file_mtime(&path, FileTime::from_unix_time(1, 0)).expect("set initial mtime");
        let fingerprint = file_fingerprint(&path).expect("fingerprint");
        record_pulse_read(path.clone(), 1, 1, fingerprint);

        fs::write(&path, "alpha changed\n").expect("mutate file");
        set_file_mtime(&path, FileTime::from_unix_time(2, 0)).expect("bump mtime");

        assert!(
            find_pulse_read(&path).is_none(),
            "ledger must miss when the file fingerprint no longer matches"
        );
        clear_pulse_ledger();
    }

    #[test]
    fn test_pulse_ledger_evicts_oldest_when_capped() {
        let _lock = lock_pulse_ledger_for_tests();
        clear_pulse_ledger();
        let workspace = tempfile::tempdir().expect("tempdir");

        let mut paths = Vec::new();
        for index in 0..(MAX_PULSE_LEDGER_ENTRIES + 4) {
            let name = format!("note-{index}.txt");
            let path = workspace.path().join(&name);
            fs::write(&path, format!("line {index}\n")).expect("write fixture");
            let fingerprint = file_fingerprint(&path).expect("fingerprint");
            record_pulse_read(path.clone(), 1, 1, fingerprint);
            paths.push(path);
        }

        for evicted in &paths[..4] {
            assert!(
                find_pulse_read(evicted).is_none(),
                "the oldest entries must be evicted once the ledger exceeds its cap"
            );
        }
        let kept = paths.last().expect("at least one entry recorded");
        assert!(
            find_pulse_read(kept).is_some(),
            "the most recent entry must remain after eviction"
        );
        clear_pulse_ledger();
    }
}
