use anyhow::{Context, Result, bail};
use std::fs;
use std::io::Write;
use std::path::Path;

use super::edit::named;
use super::patch::patched;
use super::{PendingPatch, ToolOperator};
use crate::tools::pages::{self, FilePage, Start};

impl ToolOperator {
    pub fn read_file(&self, path: &str) -> Result<String> {
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("read_file expected a file path, got a directory: {path}");
        }
        fs::read_to_string(resolved).context("Failed to read file")
    }

    /// The file from line `offset` on, at most `limit` lines and `room` characters.
    pub fn read_file_range(
        &self,
        path: &str,
        offset: Option<usize>,
        limit: Option<usize>,
        room: usize,
    ) -> Result<FilePage> {
        let start = Start::Line {
            first: offset.unwrap_or(1).max(1),
            most: limit.unwrap_or(usize::MAX),
        };
        self.read_page(path, &start, room, &|| Ok(()))
    }

    pub(crate) fn read_page(
        &self,
        path: &str,
        start: &Start,
        room: usize,
        go_on: &dyn Fn() -> Result<()>,
    ) -> Result<FilePage> {
        let path = path.trim();
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("read_file expected a file path, got a directory: {path}");
        }
        pages::read(path, &resolved, start, room, go_on)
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

    pub fn write_file(&self, path: &str, content: &str) -> Result<()> {
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("write_file expected a file path, got a directory: {path}");
        }

        if let Some(parent) = resolved.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(resolved, content).context("Failed to write file")
    }

    /// Puts a unified diff for `path` into the text of the file. Nothing is written.
    pub fn propose_patch(&self, path: &str, patch: &str) -> Result<PendingPatch> {
        let content = self.read_file_if_exists(path)?;
        let patched = patched(path, content.as_deref(), patch)?;
        let done = format!(
            "at {}: {} added, {} removed",
            named(patched.at.iter().copied()),
            patched.added,
            patched.removed
        );
        Ok(PendingPatch {
            new_content: patched.text,
            path: self.resolve_path(path)?,
            done,
        })
    }

    pub fn apply_patch(&self, pending: PendingPatch) -> Result<()> {
        self.ensure_path_is_within_workspace(&pending.path)?;

        let failed = || format!("Failed to apply patch to: {}", pending.path.display());
        let Ok(before) = fs::metadata(&pending.path) else {
            if let Some(folder) = pending.path.parent() {
                fs::create_dir_all(folder).with_context(failed)?;
            }
            return fs::write(&pending.path, &pending.new_content).with_context(failed);
        };
        // The new text takes the place of the old one in one step. Its own name is free, and it is
        // gone again when a step fails.
        let folder = pending.path.parent().unwrap_or(Path::new("."));
        let mut temp = tempfile::NamedTempFile::new_in(folder).with_context(failed)?;
        temp.write_all(pending.new_content.as_bytes())
            .with_context(failed)?;
        fs::set_permissions(temp.path(), before.permissions()).with_context(failed)?;
        temp.persist(&pending.path).with_context(failed)?;

        Ok(())
    }

    pub fn rename_file(&self, old_path: &str, new_path: &str) -> Result<String> {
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
        fs::rename(&from, &to).context("Failed to rename file")?;
        Ok(format!("Renamed {} -> {}", old_path, new_path))
    }

    pub fn list_files(&self, path: Option<&str>, max_entries: usize) -> Result<String> {
        let root = self.resolve_optional_path(path)?;
        let limit = max_entries.clamp(1, 2000);
        let mut entries = Vec::new();

        if root.is_file() {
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

        if entries.is_empty() {
            Ok("(no files found)".to_string())
        } else {
            Ok(entries.join("\n"))
        }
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
