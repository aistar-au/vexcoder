//! File versions attached to one approval, including both ends of a move.
use super::ToolOperator;
use crate::tools::source::{self, Version};
use anyhow::{Context, Result, ensure};
use std::{fs, sync::Arc};

#[derive(Debug)]
pub(crate) struct ApprovedWrite {
    path: String,
    before: Option<Snapshot>,
}

#[derive(Debug)]
struct Snapshot {
    metadata: fs::Metadata,
    #[cfg(windows)]
    id: Option<[u64; 3]>,
    version: Option<Version>,
}

impl ApprovedWrite {
    fn capture(op: &ToolOperator, path: &str, go_on: &dyn Fn() -> Result<()>) -> Result<Self> {
        let file = op.resolve_path(path)?;
        let before = match fs::metadata(&file) {
            Ok(metadata) if metadata.is_dir() => Some(Snapshot {
                metadata,
                #[cfg(windows)]
                id: None,
                version: None,
            }),
            Ok(_) => Some(source::stable(&file, |handle| {
                Ok(Snapshot {
                    metadata: handle.metadata()?,
                    #[cfg(windows)]
                    id: Some(source::file_id(handle)?),
                    version: Some(Version::read(handle, &op.memory, go_on)?),
                })
            })?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            path: path.into(),
            before,
        })
    }

    pub(crate) fn describe(&self) -> String {
        let version = match &self.before {
            None => "absent".into(),
            Some(file) => file
                .version
                .as_ref()
                .map_or_else(|| "directory".into(), Version::name),
        };
        format!("{} ({version})", self.path)
    }

    fn recheck(&self, op: &ToolOperator) -> Result<()> {
        op.require_known_write_result(&self.path)?;
        let reason = || {
            format!(
                "File changed during approval. Read {} with read_file before editing.",
                self.path
            )
        };
        // The write claim below the final comparison settles a concurrent deadline.
        let current = Self::capture(op, &self.path, &|| Ok(())).with_context(reason)?;
        let same = match (&self.before, &current.before) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                #[cfg(windows)]
                ensure!(a.id == b.id, reason());
                source::same(&a.metadata, &b.metadata) && a.version == b.version
            }
            _ => false,
        };
        ensure!(same, reason());
        Ok(())
    }
}

impl ToolOperator {
    pub(crate) fn approval_files(
        &self,
        name: &str,
        input: &serde_json::Value,
    ) -> Result<Arc<[ApprovedWrite]>> {
        let fields: &[&str] = match name {
            "rename_file" => &["old_path", "new_path"],
            "edit_file" | "apply_patch" | "write_file" => &["path"],
            _ => &[],
        };
        fields
            .iter()
            .map(|key| {
                let path = input[*key].as_str().context("Missing file path")?;
                self.require_known_write_result(path)?;
                if name == "rename_file" {
                    self.check_move_contents(path)?;
                }
                ApprovedWrite::capture(self, path, &|| self.go_on())
            })
            .collect()
    }

    pub(crate) fn recheck_approval(&self) -> Result<()> {
        for file in self.approved.iter() {
            file.recheck(self)?;
        }
        Ok(())
    }
}
