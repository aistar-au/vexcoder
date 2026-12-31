//! A task owns the index and the private bytes behind each result number.
use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const ONE: usize = 1024 * 1024;
const MEMORY: usize = 4 * ONE;
const DISK: usize = 16 * ONE;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ResultRef {
    pub number: u64,
    pub call_id: String,
    pub tool: String,
    pub bytes: usize,
    pub lines: usize,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_sha256: Option<String>,
    pub kept: bool,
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
    pub(crate) protected: std::collections::HashSet<String>,
}

impl ResultStore {
    pub(crate) fn save(
        &mut self,
        state: &Path,
        task: &str,
        id: &str,
        tool: &str,
        input: &serde_json::Value,
        text: &str,
    ) -> Result<u64> {
        let dir = folder(state, task)?;
        fs::create_dir_all(&dir)?;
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
            for old in &mut refs {
                if stored.saturating_add(bytes.len() as u64) <= DISK as u64 {
                    break;
                }
                if !old.kept || self.protected.contains(&old.call_id) {
                    continue;
                }
                let expired = dir.join(old.number.to_string());
                if expired.try_exists()? {
                    let len = expired.symlink_metadata()?.len();
                    fs::remove_file(expired)?;
                    stored = stored.saturating_sub(len);
                }
                old.kept = false;
                self.resident.retain(|(id, _)| *id != old.number);
            }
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
            retained_sha256: body
                .as_ref()
                .filter(|_| text.len() > ONE)
                .map(|bytes| format!("{:x}", Sha256::digest(bytes.as_bytes()))),
            kept: !read,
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
        Ok(number)
    }
}

pub(crate) fn page(
    state: &Path,
    task: &str,
    number: u64,
    limit: usize,
    input: &serde_json::Value,
) -> Result<String> {
    let refs = load(state, task)?;
    let item = refs
        .iter()
        .find(|r| r.number == number)
        .ok_or_else(|| anyhow::anyhow!("result_unknown"))?;
    ensure!(item.tool != "read_file", "result_not_kept");
    let path = folder(state, task)?.join(number.to_string());
    ensure!(
        item.kept
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= ONE as u64),
        "result_expired"
    );
    let text = fs::read_to_string(path).map_err(|_| anyhow::anyhow!("result_expired"))?;
    let expected = item.retained_sha256.as_ref().unwrap_or(&item.sha256);
    ensure!(
        &format!("{:x}", Sha256::digest(&text)) == expected,
        "result_expired"
    );
    let mut lines = Vec::new();
    for mut line in text.lines() {
        while line.len() > 600 {
            let split = line.floor_char_boundary(600);
            lines.push(&line[..split]);
            line = &line[split..];
        }
        lines.push(line);
    }
    let total = lines.len();
    let first = input["offset"].as_u64().unwrap_or(1).max(1) as usize;
    let limit = limit.max(1);
    let count = input["limit"]
        .as_u64()
        .unwrap_or(limit as u64)
        .clamp(1, limit as u64) as usize;
    if first > total {
        return Ok(format!("(end of result, {total} lines)"));
    }
    let last = total.min(first.saturating_add(count - 1));
    let next = if last < total {
        format!(", next offset {}", last + 1)
    } else {
        String::new()
    };
    Ok(format!(
        "(showing lines {first}-{last} of {total}{next})\n{}",
        lines[first - 1..last].join("\n")
    ))
}

#[cfg(test)]
mod tests;
