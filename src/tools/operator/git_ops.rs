use crate::git;
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

use super::{ToolOperator, non_empty_trimmed, path_to_repo_relative_string};

/// An empty answer reads as success, so it says what it means.
fn or_if_empty(told: String, nothing: &str) -> String {
    if told.is_empty() {
        nothing.into()
    } else {
        told
    }
}

impl ToolOperator {
    pub fn git_status(&self, short: bool, path: Option<&str>) -> Result<String> {
        let mut args = vec!["status".to_string()];
        if short {
            args.push("--short".to_string());
        }
        if let Some(pathspec) = path {
            args.push("--".to_string());
            args.push(self.sanitize_git_pathspec(pathspec)?);
        }
        self.run_git(args)
            .map(|told| or_if_empty(told, "No changes."))
    }

    pub fn git_diff(&self, cached: bool, path: Option<&str>) -> Result<String> {
        let mut args = vec!["diff".to_string()];
        if cached {
            args.push("--cached".to_string());
        }
        if let Some(pathspec) = path {
            args.push("--".to_string());
            args.push(self.sanitize_git_pathspec(pathspec)?);
        }
        let nothing = match cached {
            true => "Nothing is staged.",
            false => "No changes. Staged changes and new files are not shown here.",
        };
        let told = self.run_git(args)?;
        if let Some(path) = path.filter(|path| told.is_empty() && self.is_only_a_commit(path)) {
            bail!("\"{path}\" names a commit, not a file. git_show tells what a commit changed.");
        }
        Ok(or_if_empty(told, nothing))
    }

    pub fn git_log(&self, max_count: usize) -> Result<String> {
        let count = max_count.clamp(1, 100);
        self.run_git(vec![
            "log".to_string(),
            "--oneline".to_string(),
            format!("-n{count}"),
        ])
    }

    pub fn git_show(&self, revision: &str) -> Result<String> {
        let revision = non_empty_trimmed(revision)
            .context("git_show requires a non-empty 'revision' field")?;
        if revision.starts_with('-') {
            bail!("git_show requires a revision, not an option");
        }
        // After a colon comes a path, for example HEAD:src/main.rs, and it would take the suffix.
        let wanted = match revision.contains(':') {
            true => revision.to_string(),
            false => format!("{revision}^{{object}}"),
        };
        let oid = git::text(
            &self.working_dir,
            &["rev-parse", "--verify", "--end-of-options", &wanted],
        )?;
        let mut told = self.run_git(vec![
            "show".to_string(),
            "--stat".to_string(),
            "--oneline".to_string(),
            oid.clone(),
            "--".to_string(),
        ])?;
        // A line that starts with the ID is the line of a commit and not the text of a file.
        let id = told.split_whitespace().next().unwrap_or_default();
        if !told.contains('\n') && !id.is_empty() && oid.starts_with(id) {
            told.push_str("\n 0 files changed");
        }
        Ok(told)
    }

    pub fn git_add(&self, path: &str) -> Result<String> {
        let pathspec = self.sanitize_git_pathspec(path)?;
        self.run_git(vec!["add".to_string(), "--".to_string(), pathspec])?;
        Ok(format!("Staged {path}"))
    }

    pub fn git_commit(&self, message: &str) -> Result<String> {
        let message = non_empty_trimmed(message)
            .context("git_commit requires a non-empty 'message' field")?;
        self.run_git(vec![
            "commit".to_string(),
            "-m".to_string(),
            message.to_string(),
        ])
    }

    /// Git has no file with this name, but a commit.
    fn is_only_a_commit(&self, name: &str) -> bool {
        let known = |args: &[&str]| git::text(&self.working_dir, args).is_ok();
        !self.working_dir.join(name).exists()
            && !known(&["ls-files", "--error-unmatch", "--", name])
            && known(&[
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &format!("{name}^{{commit}}"),
            ])
    }

    fn sanitize_git_pathspec(&self, path: &str) -> Result<String> {
        if path.trim().is_empty() {
            bail!("Path cannot be empty");
        }
        if path == "." {
            return Ok(path.to_string());
        }
        let resolved = self.resolve_literal_path(path)?;
        let relative = resolved
            .strip_prefix(&self.working_dir)
            .context("Path escapes working directory")?;
        Ok(format!(
            ":(literal){}",
            path_to_repo_relative_string(relative)
        ))
    }

    fn run_git(&self, args: Vec<String>) -> Result<String> {
        let output = git::run(&self.working_dir, args)?;
        let stdout = String::from_utf8_lossy(&output)
            .trim_end_matches('\n')
            .to_owned();
        Ok(stdout)
    }

    pub fn repo_root(&self) -> Result<PathBuf> {
        git::root(&self.working_dir).context("inside a non-bare Git worktree required")
    }
}
