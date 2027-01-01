use crate::git;
use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use super::{ToolOperator, non_empty_trimmed, path_to_repo_relative_string};

impl ToolOperator {
    pub fn git_status(&self, short: bool, path: Option<&str>) -> Result<String> {
        let mut args = vec!["status".to_string()];
        if short {
            args.push("--short".to_string());
        }
        if let Some(pathspec) = path.filter(|path| !path.trim().is_empty()) {
            args.push("--".to_string());
            args.push(self.sanitize_git_pathspec(pathspec)?);
        }
        self.run_git(args)
    }

    pub fn git_diff(&self, cached: bool, path: Option<&str>) -> Result<String> {
        let mut args = vec!["diff".to_string()];
        if cached {
            args.push("--cached".to_string());
        }
        if let Some(pathspec) = path.filter(|path| !path.trim().is_empty()) {
            args.push("--".to_string());
            args.push(self.sanitize_git_pathspec(pathspec)?);
        }
        self.run_git(args)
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
        let oid = self.git_text(&[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{object}}"),
        ])?;
        self.run_git(vec![
            "show".to_string(),
            "--stat".to_string(),
            "--oneline".to_string(),
            oid,
            "--".to_string(),
        ])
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

    pub(super) fn sanitize_git_pathspec(&self, path: &str) -> Result<String> {
        if path == "." {
            return Ok(".".to_string());
        }
        let resolved = self.resolve_path(path)?;
        let relative = resolved
            .strip_prefix(&self.working_dir)
            .context("Path escapes working directory")?;
        Ok(path_to_repo_relative_string(relative))
    }

    /// The folder of a leased worktree, where a delegated session's commands and hooks start.
    pub(crate) fn leased_folder(&self) -> Option<&std::path::Path> {
        self.delegated.as_ref().map(|_| self.working_dir())
    }

    pub(crate) fn check_lease(&self) -> Result<()> {
        match &self.delegated {
            Some(delegated) => delegated.lease().map(drop),
            None => Ok(()),
        }
    }

    /// Runs Git in the session's folder. A leased worktree allows it only in the sandbox.
    pub(super) fn git_bytes<S: AsRef<OsStr>>(
        &self,
        args: impl IntoIterator<Item = S>,
    ) -> Result<Vec<u8>> {
        let Some(delegated) = &self.delegated else {
            return git::run(&self.working_dir, args);
        };
        let args = args.into_iter().map(|arg| arg.as_ref().to_owned());
        delegated.run(
            &self.working_dir,
            args.collect(),
            Arc::clone(&self.git_sandbox),
        )
    }

    pub(super) fn git_text(&self, args: &[&str]) -> Result<String> {
        let output = self.git_bytes(args)?;
        let line = std::str::from_utf8(git::one_line(&output));
        Ok(line.context("Git returned non-UTF-8 identity")?.to_owned())
    }

    fn run_git(&self, args: Vec<String>) -> Result<String> {
        // A path names one file. Git would take `note[1].txt` for a pattern that matches `note1.txt`.
        // A commit has no path here, and its hooks would inherit the option.
        let literal = (args[0] != "commit").then(|| "--literal-pathspecs".to_string());
        let args = literal.into_iter().chain(args);
        let output = self.git_bytes(args)?;
        // The first column of a status is a space when nothing is staged.
        let stdout = String::from_utf8_lossy(&output);
        let stdout = stdout.trim_end_matches(['\r', '\n']);
        if stdout.trim().is_empty() {
            Ok("OK".to_string())
        } else {
            Ok(stdout.to_string())
        }
    }

    pub fn repo_root(&self) -> Result<PathBuf> {
        git::root(&self.working_dir).context("inside a non-bare Git worktree required")
    }
}

#[cfg(all(test, unix))]
#[path = "git_delegated_tests.rs"]
mod delegated_tests;
