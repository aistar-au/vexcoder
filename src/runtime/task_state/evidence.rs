//! A task owns the index and the private bytes behind each result number.
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const ONE: usize = 1024 * 1024;
const MEMORY: usize = 4 * ONE;
const DISK: usize = 16 * ONE;
const WAITING: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ResultRef {
    pub number: u64,
    pub call_id: String,
    pub tool: String,
    pub bytes: usize,
    pub lines: usize,
    pub sha256: String,
    pub kept: bool,
    /// The bytes in storage may be a bounded excerpt of the original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub produced_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
}

fn folder(state: &Path, task: &str) -> Result<PathBuf> {
    ensure!(
        crate::agents::is_filesystem_safe(task),
        "Invalid task identifier"
    );
    let dir = state.join(format!("{task}.run")).join("evidence");
    crate::tools::operator::policy::assert_durable_access(&dir)?;
    for parent in dir.ancestors().take(4) {
        match parent.symlink_metadata() {
            Ok(m) => ensure!(m.is_dir(), "Invalid task storage directory"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(dir)
}

pub(super) fn load(state: &Path, task: &str) -> Result<Vec<ResultRef>> {
    let index = folder(state, task)?.join("index");
    match index.symlink_metadata() {
        Ok(m) => ensure!(m.is_file(), "Invalid result index"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    }
    let refs: Vec<ResultRef> = serde_json::from_reader(fs::File::open(index)?)?;
    for (i, entry) in refs.iter().enumerate() {
        ensure!(entry.number == i as u64 + 1, "Invalid result number");
    }
    Ok(refs)
}

fn retained(text: &str) -> Box<str> {
    if text.len() <= ONE {
        return text.into();
    }
    let note = "\n[Output omitted at the result storage limit]\n";
    let first = text.floor_char_boundary((ONE - note.len()) / 4);
    let last = text.ceil_char_boundary(text.len() - (ONE - first - note.len()));
    format!("{}{note}{}", &text[..first], &text[last..]).into_boxed_str()
}

#[derive(Default)]
pub(crate) struct ResultStore {
    resident: VecDeque<(u64, Box<str>)>,
    pub(crate) degraded: bool,
    pub(crate) current_request: Option<String>,
    pub(crate) numbers: HashMap<String, u64>,
    /// Receipts that wait for the task to have storage, or for a failed save.
    waiting: VecDeque<Delivery>,
    /// Receipts dropped from the front of the waiting ones.
    missed: u64,
}

impl ResultStore {
    pub(crate) fn hold(&mut self, delivery: Delivery) {
        if self.waiting.len() == WAITING {
            self.waiting.pop_front();
            self.missed += 1;
        }
        self.waiting.push_back(delivery);
    }

    /// A request that led to no result leaves nothing in the workspace.
    pub(crate) fn flush(&mut self, state: &Path, task: &str) -> Result<()> {
        if self.waiting.is_empty() || !folder(state, task)?.is_dir() {
            return Ok(());
        }
        let mut ready: Vec<_> = self.waiting.iter().cloned().collect();
        ready[0].missed_before = self.missed;
        record(state, task, ready)?;
        self.waiting.clear();
        self.missed = 0;
        Ok(())
    }

    pub(crate) fn save(
        &mut self,
        state: &Path,
        task: &str,
        id: &str,
        tool: &str,
        input: &serde_json::Value,
        text: &str,
    ) -> Result<()> {
        // A reused call ID must not keep the number of an earlier result.
        self.numbers.remove(id);
        let dir = folder(state, task)?;
        fs::create_dir_all(&dir)?;
        let _lock = lock_index(&dir)?;
        let mut refs = load(state, task)?;
        let number = refs.len() as u64 + 1;
        let read = tool == "read_file";
        let body = (!read).then(|| retained(text));
        let mut stored = 0;
        for item in fs::read_dir(&dir)? {
            let item = item?;
            if item.file_name().to_string_lossy().parse::<u64>().is_ok() {
                ensure!(item.file_type()?.is_file(), "Invalid result file");
                stored += item.metadata()?.len();
            }
        }
        let path = dir.join(number.to_string());
        if let Some(bytes) = &body {
            ensure!(
                stored + bytes.len() as u64 <= DISK as u64,
                "Result storage is full"
            );
            let mut tmp = NamedTempFile::new_in(&dir)?;
            tmp.write_all(bytes.as_bytes())?;
            tmp.as_file().sync_all()?;
            tmp.persist_noclobber(&path)?;
        }
        refs.push(ResultRef {
            number,
            call_id: id.into(),
            tool: tool.into(),
            bytes: text.len(),
            lines: text.lines().count(),
            sha256: format!("{:x}", Sha256::digest(text)),
            kept: !read,
            retained_bytes: body.as_deref().map(str::len),
            retained_sha256: body.as_deref().map(digest),
            produced_by: self.current_request.clone(),
            path: read
                .then(|| input["path"].as_str().map(str::to_owned))
                .flatten(),
            offset: read.then(|| input["offset"].as_u64().unwrap_or(1)),
        });
        let commit = || -> Result<()> {
            let mut tmp = NamedTempFile::new_in(&dir)?;
            serde_json::to_writer(&mut tmp, &refs)?;
            tmp.as_file().sync_all()?;
            tmp.persist(dir.join("index"))?;
            Ok(())
        };
        if let Err(error) = commit() {
            if body.is_some() {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
        self.numbers.insert(id.to_owned(), number);
        if let Some(bytes) = body {
            let mut size = bytes.len() + self.resident.iter().map(|(_, s)| s.len()).sum::<usize>();
            while size > MEMORY {
                size -= self
                    .resident
                    .pop_front()
                    .expect("one result fits in memory")
                    .1
                    .len();
            }
            self.resident.push_back((number, bytes));
        }
        Ok(())
    }
}

fn lock_index(dir: &Path) -> Result<fs::File> {
    let lock_path = dir.join("lock");
    if let Ok(metadata) = lock_path.symlink_metadata() {
        ensure!(metadata.is_file(), "Invalid result lock");
    }
    let lock = fs::File::options()
        .write(true)
        .read(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    Ok(lock)
}

pub(crate) fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

/// A request for which the endpoint opened a response. Only digests of model data persist.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct Delivery {
    pub request_id: String,
    pub pulse: usize,
    pub protocol: String,
    pub context_sha256: String,
    pub results: Vec<ShownResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub question_sources: Vec<u64>,
    /// Results in this request with no numbered source, such as those sent as text.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unlinked_results: u64,
    /// Earlier requests whose receipts were never saved.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub missed_before: u64,
}

fn is_zero(count: &u64) -> bool {
    *count == 0
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ShownResult {
    pub number: u64,
    pub provider_sha256: String,
    pub sha256: String,
    pub cleared: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feedback_sources: Vec<u64>,
}

pub(super) fn deliveries(state: &Path, task: &str) -> Result<Vec<Delivery>> {
    let path = folder(state, task)?.join("requests");
    match path.symlink_metadata() {
        Ok(m) => ensure!(
            m.is_file() && m.len() <= DISK as u64,
            "Invalid request index"
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    }
    Ok(serde_json::from_reader(fs::File::open(path)?)?)
}

fn record(state: &Path, task: &str, ready: Vec<Delivery>) -> Result<()> {
    let dir = folder(state, task)?;
    let _lock = lock_index(&dir)?;
    let mut history = deliveries(state, task)?;
    history.extend(ready);
    let mut tmp = NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(&mut tmp, &history)?;
    ensure!(
        tmp.as_file().metadata()?.len() <= DISK as u64,
        "Request index is full"
    );
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join("requests"))?;
    Ok(())
}

#[cfg(test)]
mod tests;
