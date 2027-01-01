use anyhow::{Context, Result, bail};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;

use super::patch::patched;
use super::{PendingPatch, ToolOperator, WriteFileOutcome};
use crate::edit_diff::format_edit_hunks;
use crate::tools::memory::Room;
use crate::tools::pages::{self, FilePage, Start};
use crate::tools::source::{Version, stable};

/// Only a missing file at the read itself confirms absence.
#[derive(Debug, thiserror::Error)]
#[error("Failed to read file")]
pub(crate) struct MissingRead;

fn opened<T>(result: std::io::Result<T>) -> Result<T> {
    match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(error).context(MissingRead)
        }
        other => other.context("Failed to read file"),
    }
}

/// The longest file that is changed. A change has all of the old and the new text in memory.
const MOST_CHANGED: usize = 4 * 1024 * 1024;
/// So much memory does a change need for each byte and for each line of the file.
const COPIES: usize = 4;
const FOR_A_LINE: usize = 128;

/// All of a file that has so many bytes. One that is longer or shorter by now is no part of itself.
fn exactly(source: &mut impl Read, len: usize) -> Result<String> {
    let mut bytes = Vec::with_capacity(len + 1);
    let mut source = source.take(len as u64 + 1);
    source
        .read_to_end(&mut bytes)
        .context("Failed to read file")?;
    if bytes.len() != len {
        bail!("file_changed: the file changed while it was read. Nothing was changed.");
    }
    String::from_utf8(bytes).context("Failed to read file: it is not UTF-8 text")
}

impl ToolOperator {
    pub fn read_file(&self, path: &str) -> Result<String> {
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("read_file expected a file path, got a directory: {path}");
        }
        fs::read_to_string(resolved).context("Failed to read file")
    }

    /// For a change, and for what needs all of a file at once. The room also has the other forms
    /// of the text that a change makes. A longer file is refused before it is read.
    pub(super) fn whole_text(&self, path: &str, file: &Path) -> Result<(String, Room)> {
        stable(file, |source| {
            let len = source.metadata().context("Failed to read file")?.len();
            if len > MOST_CHANGED as u64 {
                bail!(
                    "file_too_large: {path} has {len} bytes, and {MOST_CHANGED} is the most for a change or a comparison. Nothing was changed. read_file and the searches work with it."
                );
            }
            let mut room = self.memory.take(len as usize * COPIES)?;
            let text = exactly(source, len as usize)?;
            let lines = text.bytes().filter(|byte| *byte == b'\n').count();
            room.resize(text.len() * COPIES + lines * FOR_A_LINE)?;
            Ok((text, room))
        })
    }

    pub fn read_file_range(
        &self,
        path: &str,
        offset: Option<usize>,
        limit: Option<usize>,
    ) -> Result<String> {
        self.read_range(path, offset, limit).map(|(text, _)| text)
    }

    /// The flag records whether the read covered text or found an empty file.
    pub(crate) fn read_range(
        &self,
        path: &str,
        offset: Option<usize>,
        limit: Option<usize>,
    ) -> Result<(String, bool)> {
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("read_file expected a file path, got a directory: {path}");
        }
        #[cfg(test)]
        crate::test_support::reads::observe(&resolved);
        let offset = offset.unwrap_or(1);
        if offset == 0 || limit == Some(0) {
            bail!("read_file: offset and limit begin at 1");
        }
        let file = opened(fs::File::open(&resolved))?;
        let mut selected = Vec::new();
        let mut total = 0;
        for line in BufReader::with_capacity(crate::tools::source::PIECE, file).lines() {
            self.go_on()?;
            let line = line?;
            total += 1;
            if total >= offset && selected.len() < limit.unwrap_or(usize::MAX) {
                selected.push(format!("{total:>5}\t{line}"));
            }
        }
        if offset > total {
            return Ok((
                format!("(file has {total} lines, offset {offset} is past end)"),
                total == 0,
            ));
        }
        let end = offset - 1 + selected.len();
        let header = if offset > 1 || end < total {
            format!("(showing lines {offset}-{end} of {total})\n")
        } else {
            String::new()
        };
        Ok((format!("{}{}", header, selected.join("\n")), true))
    }

    pub(crate) fn read_page(&self, path: &str, start: &Start, room: usize) -> Result<FilePage> {
        let path = path.trim();
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("read_file expected a file path, got a directory: {path}");
        }
        let resolved = opened(resolved.canonicalize())?;
        self.ensure_path_is_within_workspace(&resolved)?;
        #[cfg(test)]
        crate::test_support::reads::observe(&resolved);
        self.paged(path, &resolved, start, room)
    }

    /// A part of the kept output of a result. The file is the task's own, outside the reads of
    /// the workspace.
    pub(crate) fn read_stored_page(
        &self,
        name: &str,
        file: &std::path::Path,
        start: &Start,
        room: usize,
    ) -> Result<FilePage> {
        self.paged(name, file, start, room)
    }

    fn paged(
        &self,
        path: &str,
        resolved: &std::path::Path,
        start: &Start,
        room: usize,
    ) -> Result<FilePage> {
        pages::read(path, resolved, start, room, &self.memory, &|| {
            #[cfg(test)]
            if let Some(before_piece) = &self.before_piece {
                before_piece(path);
            }
            self.go_on()
        })
    }

    /// All of a file, when it is still the one that was read.
    pub(crate) fn text_as_read(&self, path: &str, version: &Version) -> Result<(String, Room)> {
        let read = self.whole_text(path, &self.resolve_path(path)?)?;
        if Version::of_bytes(read.0.as_bytes(), &self.memory) != *version {
            bail!("file_changed: {path} is not the file that was read any more. Read it again.");
        }
        Ok(read)
    }

    pub fn read_file_if_exists(&self, path: &str) -> Result<Option<String>> {
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("read_file expected a file path, got a directory: {path}");
        }
        match fs::read_to_string(resolved) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).context("Failed to read file"),
        }
    }

    pub fn existing_path(&self, path: &str) -> Result<Option<std::path::PathBuf>> {
        let resolved = self.resolve_path(path)?;
        if resolved.exists() {
            Ok(Some(resolved))
        } else {
            Ok(None)
        }
    }

    pub fn write_file(&self, path: &str, content: &str) -> Result<WriteFileOutcome> {
        self.require_known_write_result(path)?;
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("write_file expected a file path, got a directory: {path}");
        }

        if resolved.exists() {
            let old_content = fs::read_to_string(&resolved).unwrap_or_default();
            return self
                .propose_patch(path, &old_content, content)
                .map(WriteFileOutcome::Pending);
        }

        if let Some(parent) = resolved.parent() {
            fs::create_dir_all(parent)?;
        }
        self.begin_write()?;
        fs::File::create_new(&resolved)
            .and_then(|mut file| std::io::Write::write_all(&mut file, content.as_bytes()))
            .context("Failed to write file")?;
        self.invalidate_written(&resolved);
        Ok(WriteFileOutcome::Written)
    }

    fn invalidate_written(&self, path: &Path) {
        if let Ok(path) = path.canonicalize() {
            self.reads().invalidate(&path);
        }
    }

    pub fn propose_patch(
        &self,
        path: &str,
        old_content: &str,
        new_content: &str,
    ) -> Result<PendingPatch> {
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("propose_patch expected a file path, got a directory: {path}");
        }

        let diff = format_edit_hunks(old_content, new_content, "", 2);

        Ok(PendingPatch {
            diff,
            new_content: new_content.to_string(),
            path: resolved,
            scoped: None,
        })
    }

    pub(crate) fn propose_unified_patch(&self, path: &str, patch: &str) -> Result<PendingPatch> {
        let resolved = self.resolve_path(path)?;
        let (content, mut room) = match fs::metadata(&resolved) {
            Ok(_) => {
                let (text, room) = self.whole_text(path, &resolved)?;
                (Some(text), room)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                (None, self.memory.none())
            }
            Err(error) => return Err(error.into()),
        };
        let version = content
            .as_ref()
            .map(|text| Version::of_bytes(text.as_bytes(), &self.memory));
        let patched = patched(path, content.as_deref(), patch)?;
        drop(content);
        room.resize(patched.capacity())?;
        Ok(PendingPatch {
            new_content: patched,
            path: resolved,
            diff: patch.to_owned(),
            scoped: Some((version, room)),
        })
    }

    pub fn apply_patch(&self, pending: PendingPatch) -> Result<()> {
        self.require_known_write_result(&self.to_workspace_relative_display(&pending.path))?;
        self.ensure_path_is_within_workspace(&pending.path)?;
        let folder = pending.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder)?;
        let builder = &mut tempfile::Builder::new();
        #[cfg(unix)]
        if !pending.path.try_exists()? {
            use std::os::unix::fs::PermissionsExt;
            // Match fs::write on creation. The operating system applies the current umask.
            builder.permissions(fs::Permissions::from_mode(0o666));
        }
        let mut temp = builder.tempfile_in(folder)?;
        temp.write_all(pending.new_content.as_bytes())?;
        if let Some((before, _)) = &pending.scoped {
            match before {
                Some(version) => {
                    if Version::of(&pending.path, &self.memory, &|| self.go_on())? != *version {
                        bail!("file_changed: the file changed after the patch was prepared.");
                    }
                }
                None => {
                    self.begin_write()?;
                    temp.persist_noclobber(&pending.path)?;
                    self.invalidate_written(&pending.path);
                    return Ok(());
                }
            }
        }
        let current = pending.path.canonicalize().ok();
        if let Some(path) = &current {
            fs::set_permissions(temp.path(), fs::metadata(path)?.permissions())?;
        }
        self.begin_write()?;
        temp.persist(&pending.path)
            .with_context(|| format!("Failed to apply patch to: {}", pending.path.display()))?;
        if let Some(path) = current {
            self.reads().invalidate(&path);
        }
        Ok(())
    }

    pub fn rename_file(&self, old_path: &str, new_path: &str) -> Result<String> {
        self.require_known_write_result(old_path)?;
        self.require_known_write_result(new_path)?;
        self.check_move_contents(old_path)?;
        self.check_move_contents(new_path)?;
        let from = self.resolve_path(old_path)?;
        let to = self.resolve_path(new_path)?;

        if !from.exists() {
            bail!(
                "Failed to rename file: source '{}' does not exist",
                old_path
            );
        }
        if from == to {
            return Ok(format!("Source and target are the same: {old_path}"));
        }

        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).context("Failed to create destination directory")?;
        }
        let source = from.canonicalize()?;
        let replaced = to.canonicalize().ok();
        self.begin_write()?;
        fs::rename(&from, &to).context("Failed to rename file")?;
        let mut ledger = self.reads();
        ledger.invalidate(&source);
        if let Some(path) = replaced {
            ledger.invalidate(&path);
        } else if let Ok(path) = to.canonicalize() {
            ledger.invalidate(&path);
        }
        Ok(format!("Renamed {} -> {}", old_path, new_path))
    }

    pub fn list_files(&self, path: Option<&str>, max_entries: usize) -> Result<String> {
        self.list_entries(path, max_entries).map(|(text, _)| text)
    }

    pub(crate) fn list_entries(
        &self,
        path: Option<&str>,
        max_entries: usize,
    ) -> Result<(String, bool)> {
        let root = self.resolve_optional_path(path)?;
        let limit = max_entries.clamp(1, 2000);
        let mut entries = Vec::new();

        let is_file = root.is_file();
        if is_file {
            entries.push(self.to_workspace_relative_display(&root));
        } else {
            let mut entries_in_dir: Vec<_> = fs::read_dir(&root)
                .with_context(|| format!("Failed to read directory {}", root.display()))?
                .collect::<std::result::Result<Vec<_>, _>>()
                .with_context(|| format!("Failed to list entries in {}", root.display()))?;
            entries_in_dir.sort_by_key(|entry| entry.path());

            for entry in entries_in_dir {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if should_skip_list_entry(root.as_path(), self.working_dir.as_path(), &name) {
                    continue;
                }

                let path = entry.path();
                let is_dir = entry
                    .file_type()
                    .with_context(|| format!("Failed to inspect {}", path.display()))?
                    .is_dir();
                let mut display = self.to_workspace_relative_display(&path);
                if is_dir {
                    display.push('/');
                }
                entries.push(display);
                if entries.len() >= limit {
                    break;
                }
            }
        }

        let text = if entries.is_empty() {
            "(no files found)".to_string()
        } else {
            entries.join("\n")
        };
        Ok((text, !is_file))
    }
}

fn should_skip_list_entry(root: &Path, working_dir: &Path, name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }

    if root != working_dir {
        return false;
    }

    matches!(
        name,
        "target" | "node_modules" | "__pycache__" | ".venv" | "venv" | "build" | "dist"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unified_patch_needs_one_matching_file_and_preserves_its_mode() {
        let dir = tempfile::tempdir().unwrap();
        let files = ToolOperator::new(dir.path().into());
        let path = dir.path().join("a");
        let before = "first\r\nsame\r\nsame\r\n";
        fs::write(&path, before).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions();
        for bad in [
            "--- a/b\n+++ b/b\n@@\n-first\n+other",
            "@@\n-same\n+other",
            "@@\n-first\n+other\n@@\n-missing\n+new",
            "@@\n-first\n+first",
        ] {
            assert!(files.propose_unified_patch("a", bad).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), before);
        }
        let patch = "@@\n-first\n+other";
        let proposal = files.propose_unified_patch("a", patch).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        files.apply_patch(proposal).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "other\r\nsame\r\nsame\r\n"
        );
        assert_eq!(fs::metadata(path).unwrap().permissions(), mode);
    }

    #[test]
    fn a_scoped_patch_cannot_overwrite_an_intervening_change() {
        let dir = tempfile::tempdir().unwrap();
        let files = ToolOperator::new(dir.path().into());
        let path = dir.path().join("a");
        for patch in ["@@\n+new\n", "@@\n-changed\n+new\n"] {
            let proposal = files.propose_unified_patch("a", patch).unwrap();
            let current = if path.exists() {
                "another\n"
            } else {
                "changed\n"
            };
            fs::write(&path, current).unwrap();
            assert!(files.apply_patch(proposal).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), current);
            assert_eq!(files.memory().used(), 0);
        }
    }
}
