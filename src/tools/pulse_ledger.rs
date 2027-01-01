//! Which bytes of which files the model was given. A worker writes nothing here. The conversation
//! offers a part when its result goes into the history, and the part counts only when an answer to
//! a request with it was accepted. When the result leaves the prompt, the part counts no more.
use super::ToolOperator;
use super::source::Version;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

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
    writes: BTreeMap<String, Receipt>,
    turn_reads: BTreeMap<PathBuf, DeliveredRead>,
    retrying: bool,
    /// Ordered tasks need delivered byte ranges even on the ordinary read profile.
    pub(crate) verification_reads: bool,
    /// Visible rereads since the last edit call, across attempts of this task.
    pub(crate) visible_rereads: u8,
    pub(crate) denied_call: Option<String>,
    pub(crate) round_limit: Option<u32>,
    // When the next refusal supplies a newer list, keep the successful edit receipt.
    pub(crate) next_file_receipt: Option<(String, String)>,
    pub(crate) partial_edits: std::collections::BTreeSet<String>,
    pub(crate) refused_renames: BTreeMap<String, String>,
    pub(crate) seen_refusals: std::collections::BTreeSet<usize>,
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

    /// A reminder can refer to overlapping pages. Edit authority still requires
    /// the original delivery. The offered page cannot establish its own coverage.
    pub(crate) fn repeats_visible_bytes(&self, call: &str) -> bool {
        let Some(page) = self
            .entries
            .iter()
            .find(|e| e.state == State::Offered && e.delivery.call == call)
        else {
            return false;
        };
        let page = &page.delivery;
        let mut at = page.shown.start;
        while at < page.shown.end {
            let Some(end) = self
                .entries
                .iter()
                .filter(|e| e.state == State::Accepted(self.pulse))
                .map(|e| &e.delivery)
                .filter(|d| {
                    d.path == page.path && d.version == page.version && d.shown.contains(&at)
                })
                .map(|d| d.shown.end)
                .max()
            else {
                return false;
            };
            at = end;
        }
        !page.shown.is_empty()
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

#[derive(Debug, Clone)]
struct DeliveredRead {
    round: usize,
    stamp: FileFingerprint,
    paged: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileFingerprint {
    pub(crate) len: u64,
    pub(crate) modified: SystemTime,
}

/// A valid separated rename still needs a current read of each proposed line.
pub(crate) enum SeparatedRename {
    NeedsRead,
    Ready { edited: String, line: usize },
}

pub(crate) fn read_before_editing(path: &str) -> String {
    format!("Read {path} with read_file before editing.")
}

// Write receipts belong to the active task. Only a delivered read can
// grant read authority for a later edit.
#[derive(Debug, Clone)]
pub(crate) struct ApprovedWrite {
    path: String,
    before: Option<String>,
    before_identity: Option<Identity>,
    intended: Option<String>,
    separated_line: Option<usize>,
}

#[derive(Debug, Clone)]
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
    file_id: [u64; 3],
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
        if before.file_id == other.file_id {
            return Ok(true);
        }
        Ok(before.canonical == other.canonical)
    }

    pub(crate) fn separated_edit(&self, path: &str, source: &str) -> Option<SeparatedRename> {
        let line = self.separated_line?;
        if self.path != path || self.before.as_deref() != Some(source) {
            return None;
        }
        Some(SeparatedRename::Ready {
            edited: self.intended.clone()?,
            line,
        })
    }

    pub(crate) fn separated_preview(&self) -> Option<String> {
        self.separated_line?;
        let hunks = crate::edit_diff::format_edit_hunks(
            self.before.as_deref()?,
            self.intended.as_deref()?,
            "",
            2,
        );
        Some(format!("path: {}\n{hunks}", self.path))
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
        file_id: super::source::file_id(&handle)?,
    }))
}

impl PulseLedger {
    pub(crate) fn begin_retry(&mut self) {
        self.turn_reads.clear();
        self.retrying = true;
    }

    pub(crate) fn retrying(&self) -> bool {
        self.retrying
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
        if let Some(path) = input["path"].as_str()
            && let Ok(Some(file)) = op.existing_path(path)
            && !output.is_empty()
            && !output.starts_with("(file has ")
            && input["limit"].as_u64() != Some(0)
            && let Ok(stamp) = file_fingerprint(&file)
        {
            self.turn_reads.insert(
                file,
                DeliveredRead {
                    round,
                    stamp,
                    paged: false,
                },
            );
        }
    }

    pub(crate) fn delivered_page(&mut self, round: usize, file: PathBuf) {
        if self.retrying
            && let Ok(stamp) = file_fingerprint(&file)
        {
            self.turn_reads.insert(
                file,
                DeliveredRead {
                    round,
                    stamp,
                    paged: true,
                },
            );
        }
    }

    pub(crate) fn has_current_read(&self, op: &ToolOperator, path: &str) -> bool {
        if op.needs_read(path) {
            return false;
        }
        let Ok(Some(file)) = op.existing_path(path) else {
            return false;
        };
        if let Some(read) = self.turn_reads.get(&file)
            && !read.paged
        {
            return file_fingerprint(&file).ok() == Some(read.stamp);
        }
        file.canonicalize().is_ok_and(|p| {
            op.ensure_path_is_within_workspace(&p).is_ok()
                && (!self.retrying || self.turn_reads.contains_key(&p))
                && Self::has_current_page(op, &p)
        })
    }

    // A page counts only after an answer to the request that carried it.
    fn has_current_page(op: &ToolOperator, file: &Path) -> bool {
        let Ok(now) = Version::of(file, op.memory(), &|| op.go_on()) else {
            return false;
        };
        op.reads()
            .reads(file, &now)
            .iter()
            .any(|read| read.shown.as_ref().is_some_and(|span| !span.is_empty()))
    }

    pub(crate) fn forget_retry_reads_through(&mut self, round: usize) {
        self.turn_reads.retain(|_, read| read.round > round);
    }

    // During dispatch a read from the same response cannot authorize a write.
    // Feedback for the next response can use every delivered round.
    pub(crate) fn requires_edit_read(
        &self,
        op: &ToolOperator,
        path: &str,
        dispatch_round: Option<usize>,
    ) -> bool {
        if op.needs_read(path) {
            return true;
        }
        if !self.retrying {
            return false;
        }
        let Ok(Some(file)) = op.existing_path(path) else {
            return false;
        };
        let read = self
            .turn_reads
            .get(&file)
            .or_else(|| self.turn_reads.get(&file.canonicalize().ok()?));
        read.is_none_or(|read| dispatch_round.is_some_and(|round| read.round >= round))
            || !self.has_current_read(op, path)
    }

    pub(crate) fn retry_guard(
        &self,
        op: &ToolOperator,
        round: usize,
        name: &str,
        input: &serde_json::Value,
    ) -> Option<String> {
        if !self.retrying {
            return None;
        }
        let keys: &[&str] = match name {
            "edit_file" | "apply_patch" | "write_file" => &["path"],
            "rename_file" => &["old_path", "new_path"],
            _ => return None,
        };
        for key in keys {
            let path = input[key].as_str()?;
            if self.requires_edit_read(op, path, Some(round)) {
                return Some(read_before_editing(path));
            }
        }
        None
    }

    #[cfg(test)]
    pub(crate) fn proposal(
        op: &ToolOperator,
        name: &str,
        input: &serde_json::Value,
    ) -> Result<Vec<ApprovedWrite>> {
        Self::proposal_with_rename(op, name, input, |_| None)
    }

    pub(crate) fn proposal_with_rename(
        op: &ToolOperator,
        name: &str,
        input: &serde_json::Value,
        missing: impl FnOnce(&str) -> Option<SeparatedRename>,
    ) -> Result<Vec<ApprovedWrite>> {
        let field = |key: &str| input[key].as_str().context("Missing approved field");
        let load = |path: &str| -> Result<ApprovedWrite> {
            Ok(ApprovedWrite {
                before_identity: identity(op, path)?,
                path: op.workspace_key(path)?,
                before: op.read_file_if_exists(path)?,
                intended: None,
                separated_line: None,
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
            op.preview_edit(
                &write.path,
                field("old_str")?,
                field("new_str")?,
                |source| {
                    if write.before.as_deref() != Some(source) {
                        return None;
                    }
                    let rename = missing(source)?;
                    if let SeparatedRename::Ready { line, .. } = &rename {
                        write.separated_line = Some(*line);
                    }
                    Some(rename)
                },
            )?
        } else if name == "apply_patch"
            && let Some(patch) = input["patch"].as_str()
        {
            op.propose_unified_patch(&write.path, patch)?.new_content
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
                separated_line: None,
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
    fn test_pulse_ledger_records_and_finds_matching_fingerprint() {
        let root = tempfile::tempdir().unwrap();
        let op = ToolOperator::new(root.path().into());
        let path = root.path().join("note.txt");
        let text = "alpha\nbravo\ncharlie\n";
        std::fs::write(&path, text).unwrap();
        let mut ledger = PulseLedger::default();
        let stamp = file_fingerprint(&path).unwrap();
        let input = serde_json::json!({"path": "note.txt","offset":1,"limit":3});
        ledger.delivered_read(&op, 1, &input, text);
        let key = op.existing_path("note.txt").unwrap().unwrap();
        assert_eq!(ledger.turn_reads[&key].stamp, stamp);
        assert!(ledger.has_current_read(&op, "note.txt"));

        let now = Version::of(&path, op.memory(), &|| Ok(())).unwrap();
        ledger.offer(Delivery {
            path: path.clone(),
            ..part("one", "note.txt", text, 0..text.len() as u64)
        });
        ledger.accept();
        let reads = ledger.reads(&path, &now);
        assert_eq!(reads.len(), 1);
        assert_eq!(reads[0].lines, (1, 3));
        assert_eq!(reads[0].shown, Some(0..text.len() as u64));
    }

    #[test]
    fn test_pulse_ledger_misses_after_file_mutates() {
        use filetime::{FileTime, set_file_mtime};
        let root = tempfile::tempdir().unwrap();
        let op = ToolOperator::new(root.path().into());
        let path = root.path().join("note.txt");
        std::fs::write(&path, "alpha\n").unwrap();
        set_file_mtime(&path, FileTime::from_unix_time(1, 0)).unwrap();
        let mut ledger = PulseLedger::default();
        ledger.delivered_read(&op, 1, &serde_json::json!({"path":"note.txt"}), "alpha\n");
        ledger.offer(Delivery {
            path: path.clone(),
            lines: (1, 1),
            ..part("one", "note.txt", "alpha\n", 0..6)
        });
        ledger.accept();
        assert!(ledger.has_current_read(&op, "note.txt"));
        assert!(ledger.has(&path, &version("alpha\n"), &(0..6)));

        std::fs::write(&path, "alpha changed\n").unwrap();
        set_file_mtime(&path, FileTime::from_unix_time(2, 0)).unwrap();
        assert!(!ledger.has_current_read(&op, "note.txt"));
        let now = Version::of(&path, op.memory(), &|| Ok(())).unwrap();
        assert!(ledger.reads(&path, &now).is_empty());
        assert!(ledger.changed(&path, &now));
    }

    #[test]
    fn reminder_combines_only_retained_pages_of_the_same_version() {
        let mut ledger = PulseLedger::default();
        ledger.offer(part("first", "a", "alpha", 0..3));
        ledger.offer(part("second", "a", "alpha", 2..5));
        ledger.accept();
        ledger.offer(part("again", "a", "alpha", 0..5));
        assert!(ledger.repeats_visible_bytes("again"));
        assert!(!ledger.has(Path::new("a"), &version("alpha"), &(0..5)));
        ledger.revoke("first");
        ledger.offer(part("other", "b", "alpha", 0..3));
        ledger.offer(part("changed", "a", "bravo", 0..3));
        ledger.accept();
        ledger.offer(part("again", "a", "alpha", 0..5));
        assert!(!ledger.repeats_visible_bytes("again"));
    }

    #[test]
    fn retry_requires_a_current_nonempty_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut op = ToolOperator::new(dir.path().into());
        std::fs::write(dir.path().join("a"), "alpha").unwrap();
        let input = serde_json::json!({"path":"a"});
        let file = dir.path().join("a").canonicalize().unwrap();
        let mut ledger = PulseLedger::default();
        ledger.begin_retry();
        ledger.delivered_page(1, file.clone());
        let blocked = |ledger: &PulseLedger, op: &ToolOperator| {
            ledger.retry_guard(op, 2, "edit_file", &input).is_some()
        };
        let page = |shown| Delivery {
            path: file.clone(),
            ..part("one", "a", "alpha", shown)
        };
        op.reads().offer(page(0..0));
        op.reads().accept();
        assert!(blocked(&ledger, &op));
        op.reads().offer(page(0..5));
        assert!(blocked(&ledger, &op));
        op.reads().accept();
        assert!(!blocked(&ledger, &op));
        assert!(ledger.retry_guard(&op, 1, "edit_file", &input).is_some());
        std::fs::write(&file, "bravo").unwrap();
        assert!(blocked(&ledger, &op));
        std::fs::write(&file, "alpha").unwrap();
        ledger.delivered_page(1, file.clone());
        op.reads().revoke("one");
        assert!(blocked(&ledger, &op));
        op.reads().offer(page(0..5));
        op.reads().accept();
        assert!(!blocked(&ledger, &op));
        op.begin_pulse();
        assert!(blocked(&ledger, &op));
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
