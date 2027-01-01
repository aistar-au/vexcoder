use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::super::memory::Memory;
use super::super::pulse_ledger::PulseLedger;
use super::super::workspace_ignore::WorkspaceIgnore;
use super::{ToolOperator, non_empty_trimmed, path_to_repo_relative_string};

pub(crate) struct WriteKeys {
    files: Vec<PathBuf>,
    folder: bool,
    ignores_case: bool,
}

impl ToolOperator {
    pub(super) fn begin_write(&self) -> Result<()> {
        #[cfg(test)]
        if let Some(before_persist) = &self.before_persist {
            before_persist();
        }
        self.recheck_approval()?;
        if let Some(claim) = &self.write_claim
            && claim.swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            bail!("The tool timed out before the write.");
        }
        #[cfg(test)]
        if let Some(after_claim) = &self.after_claim {
            after_claim();
        }
        Ok(())
    }

    pub(crate) fn recheck_approval(&self) -> Result<()> {
        if let Some(writes) = &self.approved_writes {
            for write in writes.iter() {
                write.recheck(self)?;
            }
        }
        self.recheck_files()
    }

    pub fn new(working_dir: PathBuf) -> Self {
        let canonical_working_dir =
            fs::canonicalize(&working_dir).unwrap_or_else(|_| working_dir.clone());
        let delegated = crate::git::Delegated::find(&working_dir).map(Arc::new);
        Self {
            delegated,
            write_claim: None,
            approved: Default::default(),
            working_dir,
            canonical_working_dir,
            approved_writes: None,
            git_review: None,
            git_sandbox: Arc::new(crate::git::OsSandbox::default()),
            ignores_case: Default::default(),
            reads: Default::default(),
            memory: Memory::default(),
            stopped: None,
            #[cfg(test)]
            before_piece: None,
            #[cfg(test)]
            before_persist: None,
            #[cfg(test)]
            after_claim: None,
        }
    }

    pub(crate) fn memory(&self) -> &Memory {
        &self.memory
    }

    #[cfg(test)]
    pub(crate) fn set_memory(&mut self, memory: Memory) {
        self.memory = memory;
    }

    /// A copy for one call, whose reads end at the next piece when `stopped` says so.
    pub(crate) fn until(&self, stopped: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let mut copy = self.clone();
        copy.stopped = Some(Arc::new(stopped));
        copy
    }

    pub(crate) fn go_on(&self) -> Result<()> {
        match &self.stopped {
            Some(stopped) if stopped() => bail!("the call was stopped"),
            _ => Ok(()),
        }
    }

    /// For a new pulse. A call of the last one that is still running keeps the old list.
    pub(crate) fn begin_pulse(&mut self) {
        let next = self.reads().next_pulse();
        self.reads = Arc::new(Mutex::new(next));
    }

    /// Nothing that was read counts any more.
    pub(crate) fn forget_reads(&mut self) {
        let uncertain = std::mem::take(&mut self.reads().uncertain);
        self.reads = Default::default();
        self.reads().uncertain = uncertain;
    }

    // Resolve links and volume-specific spelling before a write can stall.
    // A new file uses the nearest existing directory and the remaining names.
    fn file_key(&self, path: &str) -> Result<PathBuf> {
        let file = self.workspace_path(path)?;
        self.resolve_key(&file, 32)
    }

    fn resolve_key(&self, file: &Path, links: usize) -> Result<PathBuf> {
        let mut prefix = file;
        loop {
            match prefix.canonicalize() {
                Ok(mut real) => {
                    if !real.starts_with(&self.canonical_working_dir) {
                        bail!(
                            "Security error: path escapes working directory via symlink or traversal: {}",
                            file.display()
                        );
                    }
                    if prefix != file {
                        let suffix = file.strip_prefix(prefix)?;
                        if suffix.components().any(|c| c == Component::ParentDir) {
                            bail!("Unresolved directory in file path");
                        }
                        real.push(suffix);
                    }
                    return Ok(real);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let folder = prefix.parent().context("Missing workspace directory")?;
                    // An absent destination can still have a link pointing to it.
                    // Resolve relative links from the directory containing the link.
                    match fs::symlink_metadata(prefix) {
                        Ok(metadata) if metadata.is_symlink() => {
                            let remaining = links.checked_sub(1).context("Too many file links")?;
                            let mut next = folder.join(fs::read_link(prefix)?);
                            if prefix != file {
                                next.push(file.strip_prefix(prefix)?);
                            }
                            return self.resolve_key(&next, remaining);
                        }
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                        _ => prefix = folder,
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    pub(crate) fn write_keys(&self, input: &serde_json::Value) -> Result<WriteKeys> {
        // A patch or move can replace the directory entry instead of following
        // its link. Resolve both names before the operation can stall.
        let mut files = Vec::new();
        for path in ["path", "old_path", "new_path"]
            .iter()
            .filter_map(|key| input[*key].as_str())
        {
            let file = self.workspace_path(path)?;
            let resolved = self.resolve_key(&file, 32)?;
            let folder = file.parent().context("Missing directory")?;
            let entry = self
                .resolve_key(folder, 32)?
                .join(file.file_name().context("Missing file name")?);
            if resolved != entry {
                files.push(entry);
            }
            files.push(resolved);
        }
        let folder = input["old_path"].is_string() && files.first().is_some_and(|p| p.is_dir());
        let ignores_case = *self.ignores_case.get_or_init(|| {
            // Probe an existing name without creating a file in the workspace.
            for dir in self.canonical_working_dir.ancestors() {
                let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let mut other = name.to_owned();
                if let Some(i) = name.find(|c: char| c.is_ascii_alphabetic()) {
                    let letter = &mut other[i..i + 1];
                    if letter.as_bytes()[0].is_ascii_uppercase() {
                        letter.make_ascii_lowercase();
                    } else {
                        letter.make_ascii_uppercase();
                    }
                    return dir
                        .with_file_name(other)
                        .canonicalize()
                        .is_ok_and(|real| real == dir);
                }
            }
            cfg!(windows)
        });
        Ok(WriteKeys {
            files,
            folder,
            ignores_case,
        })
    }

    #[cfg(test)]
    pub(crate) fn uncertain_write(&self, input: &serde_json::Value) {
        self.mark_uncertain(&self.write_keys(input).unwrap());
    }

    // A started write can still hold the device. Use only the saved keys here.
    pub(crate) fn mark_uncertain(&self, keys: &WriteKeys) {
        let mut reads = self.reads();
        for file in &keys.files {
            reads.mark_uncertain(file, keys.folder, keys.ignores_case);
        }
    }

    pub(crate) fn needs_read(&self, path: &str) -> bool {
        if self.reads().uncertain.is_empty() {
            return false;
        }
        match self.file_key(path) {
            Ok(key) => self.reads().uncertain.contains(&key),
            Err(_) => true,
        }
    }

    pub(super) fn require_known_write_result(&self, path: &str) -> Result<()> {
        if self.needs_read(path) {
            bail!("Read {path} with read_file before editing.");
        }
        Ok(())
    }

    pub(super) fn check_move_contents(&self, path: &str) -> Result<()> {
        if self.reads().uncertain.is_empty() {
            return Ok(());
        }
        let folder = self.file_key(path)?;
        if let Some(relative) = self.reads().uncertain.below(&folder) {
            let file = path_to_repo_relative_string(&Path::new(path).join(relative));
            bail!("Read {file} with read_file before moving {path}.");
        }
        Ok(())
    }

    pub(crate) fn offer_confirmation(&self, id: &str, path: &str) {
        if !self.reads().uncertain.is_empty()
            && let Ok(key) = self.file_key(path)
        {
            let mut reads = self.reads();
            if reads.uncertain.contains(&key) {
                reads.confirmations.insert(id.into(), key);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn read_again(&self, path: &str) {
        if !self.reads().uncertain.is_empty()
            && let Ok(key) = self.file_key(path)
        {
            self.reads().uncertain.remove(&key);
        }
    }

    pub(crate) fn reads(&self) -> MutexGuard<'_, PulseLedger> {
        self.reads.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(in super::super) fn resolve_path(&self, path: &str) -> Result<PathBuf> {
        let normalized = self.workspace_path(path)?;
        self.ensure_path_is_within_workspace(&normalized)?;
        Ok(normalized)
    }

    fn workspace_path(&self, path: &str) -> Result<PathBuf> {
        // Spaces are part of a file name.
        if path.trim().is_empty() {
            bail!("Path cannot be empty");
        }

        if path.starts_with('/') || path.contains('\\') {
            bail!("Security error: absolute or platform-specific path not allowed: {path}");
        }

        let relative_path = Path::new(path);
        for component in relative_path.components() {
            if matches!(component, Component::ParentDir) {
                bail!("Security error: path traversal detected: {path}");
            }
        }

        let requested = self.working_dir.join(relative_path);
        Ok(self.normalize_path(&requested))
    }

    pub(in super::super) fn ensure_path_is_within_workspace(&self, path: &Path) -> Result<()> {
        self.resolve_key(path, 32).map(|_| ())
    }

    fn normalize_path(&self, path: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for component in path.components() {
            match component {
                Component::CurDir => {}
                Component::Normal(seg) => out.push(seg),
                Component::ParentDir => {
                    if out.components().count() > self.working_dir.components().count() {
                        out.pop();
                    }
                }
                Component::RootDir => out.push(component.as_os_str()),
                Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            }
        }
        out
    }

    pub(in super::super) fn resolve_optional_path(&self, path: Option<&str>) -> Result<PathBuf> {
        match path.and_then(non_empty_trimmed) {
            None => Ok(self.working_dir.clone()),
            Some(".") => Ok(self.working_dir.clone()),
            Some(value) => self.resolve_path(value),
        }
    }

    pub(crate) fn workspace_key(&self, path: &str) -> Result<String> {
        let resolved = self.resolve_path(path)?;
        Ok(self.to_workspace_relative_display(&resolved))
    }

    pub fn to_workspace_relative_display(&self, path: &Path) -> String {
        path.strip_prefix(&self.working_dir)
            .map(path_to_repo_relative_string)
            .unwrap_or_else(|_| path_to_repo_relative_string(path))
    }

    pub fn working_dir(&self) -> &Path {
        &self.working_dir
    }

    pub(super) fn walk_workspace_files(&self, root: &Path) -> Result<Vec<PathBuf>> {
        let ignore = WorkspaceIgnore::load(&self.working_dir);
        self.walk_workspace_files_ignoring(root, &ignore)
    }

    pub(in super::super) fn walk_workspace_files_ignoring(
        &self,
        root: &Path,
        ignore: &WorkspaceIgnore,
    ) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        let mut stack = vec![root.to_path_buf()];

        while let Some(path) = stack.pop() {
            if self.ensure_path_is_within_workspace(&path).is_err() {
                continue;
            }

            let is_dir = path.is_dir();
            let rel = path
                .strip_prefix(&self.working_dir)
                .map(path_to_repo_relative_string)
                .unwrap_or_default();
            if !rel.is_empty() && ignore.is_ignored(&rel, is_dir) {
                continue;
            }

            if is_dir {
                let mut entries_in_dir: Vec<_> = fs::read_dir(&path)
                    .with_context(|| format!("Failed to read directory {}", path.display()))?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .with_context(|| format!("Failed to list entries in {}", path.display()))?;
                entries_in_dir.sort_by_key(|entry| entry.path());
                for entry in entries_in_dir {
                    let entry_path = entry.path();
                    if self.ensure_path_is_within_workspace(&entry_path).is_ok() {
                        stack.push(entry_path);
                    }
                }
                continue;
            }

            files.push(path);
        }

        Ok(files)
    }
}
