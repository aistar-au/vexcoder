//! What one decision about `git_add` or `git_commit` covers. It is used once. The worktree lease
//! in `git::sandbox` is a separate permission.
use super::ToolOperator;
use crate::git::{self, GitTool};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// A longer list cannot be reviewed in one prompt.
const MOST_PATHS: usize = 100;
const MISSING: &str = "This Git call has no approval of its own. Request a new decision.";

#[derive(Debug)]
pub(crate) enum GitReview {
    Add {
        asked: String,
        paths: Vec<String>,
        /// One entry for each path, as `contents` read it for the decision.
        contents: Vec<Option<String>>,
    },
    Commit {
        message: String,
        tree: String,
        staged: Vec<String>,
        state: State,
    },
}

/// The index and the files that move with HEAD, as they were when the user was asked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct State(Vec<(PathBuf, Option<String>)>);

impl State {
    fn read(files: impl IntoIterator<Item = PathBuf>) -> Result<Self> {
        let digest = |path: &Path| match std::fs::read(path) {
            Ok(bytes) => Ok(Some(format!("{:x}", Sha256::digest(bytes)))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        };
        let files = files.into_iter().map(|path| {
            let digest = digest(&path)?;
            Ok((path, digest))
        });
        files.collect::<Result<_>>().map(Self)
    }

    /// Reads the files again. It starts no Git process.
    fn holds(&self) -> Result<bool> {
        Ok(*self == Self::read(self.0.iter().map(|(path, _)| path.clone()))?)
    }
}

/// What `git add` would record for each path: a link's target, or a file's bytes and executable
/// bit. A removed path has no entry. It starts no Git process.
fn contents(dir: &Path, paths: &[String]) -> Result<Vec<Option<String>>> {
    let entry = |path: &String| content(&dir.join(path)).with_context(|| format!("{path:?}"));
    paths.iter().map(entry).collect()
}

fn content(path: &Path) -> Result<Option<String>> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let found = match std::fs::symlink_metadata(path) {
        Ok(found) => found,
        Err(error) if matches!(error.kind(), NotFound | NotADirectory) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut digest = Sha256::new();
    let mode = if found.is_symlink() {
        digest.update(std::fs::read_link(path)?.as_os_str().as_encoded_bytes());
        "120000"
    } else {
        ensure!(
            found.is_file(),
            "A folder or nested repository cannot be bound to a decision."
        );
        std::io::copy(&mut std::fs::File::open(path)?, &mut digest)?;
        if executable(&found) {
            "100755"
        } else {
            "100644"
        }
    };
    Ok(Some(format!("{mode} {:x}", digest.finalize())))
}

#[cfg(unix)]
fn executable(found: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    found.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn executable(_found: &std::fs::Metadata) -> bool {
    false
}

fn names(output: &[u8]) -> Result<Vec<String>> {
    let text = std::str::from_utf8(output).context("A file name is not UTF-8")?;
    Ok(text.split_terminator('\0').map(str::to_owned).collect())
}

impl GitReview {
    /// The same facts for a client of the local API.
    pub(crate) fn envelope(&self) -> crate::runtime::GitReviewEnvelope {
        let (paths, tree, message) = match self {
            Self::Add { paths, .. } => (paths, None, None),
            Self::Commit {
                message,
                tree,
                staged,
                ..
            } => (staged, Some(tree.clone()), Some(message.clone())),
        };
        crate::runtime::GitReviewEnvelope {
            paths: paths.iter().take(MOST_PATHS).cloned().collect(),
            path_count: paths.len(),
            tree,
            message,
        }
    }

    /// The text of the prompt. Names are quoted, so a space or a line break in one is visible.
    pub(crate) fn describe(&self) -> String {
        let list = |paths: &[String]| {
            let mut lines: Vec<String> = paths
                .iter()
                .take(MOST_PATHS)
                .map(|path| format!("  {path:?}"))
                .collect();
            if paths.len() > MOST_PATHS {
                lines.push(format!("  and {} more", paths.len() - MOST_PATHS));
            }
            lines.join("\n")
        };
        match self {
            Self::Add { paths, .. } => {
                format!("Stage these paths only ({}):\n{}", paths.len(), list(paths))
            }
            Self::Commit {
                message,
                tree,
                staged,
                ..
            } => format!(
                "Commit these staged paths ({}), tree {tree}\nMessage: {message}\n{}",
                staged.len(),
                list(staged)
            ),
        }
    }
}

impl ToolOperator {
    /// Looks up what the user will be asked about. Other tools have no Git review.
    pub(crate) fn review_git(
        &self,
        name: &str,
        input: &serde_json::Value,
    ) -> Result<Option<GitReview>> {
        // A lease that no longer holds is the reason to give, before any path of the call.
        if GitTool::changes_repository(name) {
            self.check_lease()?;
        }
        match GitTool::from_name(name) {
            Some(GitTool::Add) => {
                let asked = input["path"].as_str().context("Missing path")?;
                self.review_add(asked).map(Some)
            }
            Some(GitTool::Commit) => {
                let message = input["message"].as_str().context("Missing message")?;
                self.review_commit(message.trim()).map(Some)
            }
            Some(
                GitTool::Status | GitTool::Diff | GitTool::Log | GitTool::Show | GitTool::Output,
            )
            | None => Ok(None),
        }
    }

    fn review_add(&self, asked: &str) -> Result<GitReview> {
        let pathspec = self.sanitize_git_pathspec(asked)?;
        let output = self.git_bytes([
            "--literal-pathspecs",
            "ls-files",
            "-z",
            "--modified",
            "--deleted",
            "--others",
            "--exclude-standard",
            "--",
            &pathspec,
        ])?;
        let mut paths = names(&output)?;
        paths.sort();
        paths.dedup();
        ensure!(!paths.is_empty(), "{asked} has no change to stage.");
        ensure!(
            paths.len() <= MOST_PATHS,
            "{asked} has {} changed paths. Stage at most {MOST_PATHS} at a time.",
            paths.len()
        );
        let contents = contents(self.working_dir(), &paths)?;
        Ok(GitReview::Add {
            asked: asked.into(),
            paths,
            contents,
        })
    }

    fn review_commit(&self, message: &str) -> Result<GitReview> {
        let files = ["index", "HEAD", "logs/HEAD"]
            .iter()
            .map(|name| {
                let args = ["rev-parse", "--path-format=absolute", "--git-path", name];
                git::path_from_bytes(git::one_line(&self.git_bytes(args)?))
            })
            .collect::<Result<Vec<_>>>()?;
        // Git may save the tree in the index, so the state is read after that.
        self.git_text(&["write-tree"])
            .context("The staged files do not form a tree. Resolve conflicts first.")?;
        let state = State::read(files)?;
        let tree = self.git_text(&["write-tree"])?;
        let staged = self.git_bytes(["diff", "--cached", "--name-only", "--no-renames", "-z"])?;
        ensure!(
            state.holds()?,
            "The staged files are changing. Try again when no other Git command runs."
        );
        Ok(GitReview::Commit {
            message: message.into(),
            tree,
            staged: names(&staged)?,
            state,
        })
    }

    /// Stages the reviewed paths, or starts no Git process when one of them changed. A file that
    /// appeared later in a folder is left out.
    pub(crate) fn reviewed_add(&self, asked: &str) -> Result<String> {
        let (paths, reviewed) = match self.git_review.as_deref() {
            Some(GitReview::Add {
                asked: seen,
                paths,
                contents,
            }) if seen == asked => (paths, contents),
            _ => bail!(MISSING),
        };
        ensure!(
            contents(self.working_dir(), paths)? == *reviewed,
            "The files to stage changed after approval. Request a new decision."
        );
        let args = ["--literal-pathspecs", "add", "--"].into_iter();
        self.git_bytes(args.chain(paths.iter().map(String::as_str)))?;
        let quoted: Vec<String> = paths.iter().map(|path| format!("{path:?}")).collect();
        Ok(format!("Staged {}", quoted.join(", ")))
    }

    /// Commits what was reviewed, or starts no Git process.
    pub(crate) fn reviewed_commit(&self, message: &str) -> Result<String> {
        match self.git_review.as_deref() {
            Some(GitReview::Commit {
                message: seen,
                state,
                ..
            }) if seen == message => ensure!(
                state.holds()?,
                "The staged files or HEAD changed after approval. Request a new decision."
            ),
            _ => bail!(MISSING),
        }
        self.git_commit(message)
    }
}

#[cfg(test)]
#[path = "git_review_tests.rs"]
mod tests;
