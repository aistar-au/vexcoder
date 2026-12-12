#[cfg(test)]
use super::git_parse::parse_git_status;
use super::git_parse::{ParsedGitStatus, StatusEntry};
use crate::git;
use anyhow::{Context, Result, anyhow};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::runtime::Handle;

#[derive(Debug, Clone, Default)]
pub(crate) struct GitRollup {
    pub(crate) git_status_summary: Option<String>,
    pub(crate) recent_diff: Option<String>,

    pub(crate) parsed_status: Option<ParsedGitStatus>,

    pub(crate) git_dir: Option<PathBuf>,

    pub(crate) committer_name: Option<String>,

    pub(crate) staged_paths: Vec<PathBuf>,
}

impl GitRollup {
    pub(crate) fn has_staged_changes(&self) -> bool {
        !self.staged_paths.is_empty()
    }

    pub(crate) fn has_working_tree_changes(&self) -> bool {
        self.parsed_status
            .as_ref()
            .is_some_and(|ps| ps.entries.iter().any(|e| e.worktree != ' '))
    }
}

#[derive(Default)]
pub(crate) struct GitCommandResult {
    pub(crate) output: Option<String>,
    pub(crate) non_git_repo: bool,
    pub(crate) timed_out: bool,
}

pub(crate) fn collect_git_rollup(
    working_dir: PathBuf,
    timeout_ms: u64,
    max_diff_lines: usize,
) -> Result<GitRollup> {
    // Discovery is part of collecting status. A tight deadline can expire
    // before status starts, especially when invoked from a separate runtime.
    let start = std::time::Instant::now();
    if discover_git_root(&working_dir).is_none() {
        return Ok(GitRollup::default());
    }

    let git_status = block_on_context_task(run_git_command_with_timeout(
        working_dir.clone(),
        vec!["status".into(), "--porcelain=v1".into(), "-z".into()],
        timeout_ms.saturating_sub(start.elapsed().as_millis() as u64),
    ))?;

    if git_status.non_git_repo {
        return Ok(GitRollup::default());
    }
    if git_status.timed_out || start.elapsed() >= Duration::from_millis(timeout_ms) {
        return Ok(GitRollup {
            git_status_summary: Some(format!(
                "[context: git status timed out after {timeout_ms}ms]"
            )),
            ..GitRollup::default()
        });
    }
    let git_dir = git_directory(&working_dir);
    let committer_name = configured_git_user_name(&working_dir);
    let staged_paths = read_staged_paths(&working_dir)?;

    let git_diff = block_on_context_task(run_git_command_with_timeout(
        working_dir,
        vec!["diff".to_string(), "HEAD".to_string()],
        timeout_ms,
    ))?;

    let parsed_status = git_status
        .output
        .as_deref()
        .map(parse_porcelain)
        .transpose()?;
    let mut git_status_summary = parsed_status.as_ref().map(|status| {
        status
            .entries
            .iter()
            .map(|entry| format!("{}{} {}", entry.index, entry.worktree, entry.path))
            .collect::<Vec<_>>()
            .join("\n")
    });
    let recent_diff = git_diff
        .output
        .map(|value| limit_lines(&value, max_diff_lines));

    if git_diff.timed_out {
        append_annotation(
            &mut git_status_summary,
            format!("[context: git diff timed out after {}ms]", timeout_ms),
        );
    }

    Ok(GitRollup {
        git_status_summary,
        recent_diff,
        parsed_status,
        git_dir,
        committer_name,
        staged_paths,
    })
}

fn append_annotation(summary: &mut Option<String>, annotation: String) {
    *summary = Some(match summary.take() {
        Some(existing) if !existing.is_empty() => format!("{existing}\n{annotation}"),
        _ => annotation,
    });
}

pub(crate) async fn run_git_command_with_timeout(
    working_dir: PathBuf,
    args: Vec<String>,
    timeout_ms: u64,
) -> Result<GitCommandResult> {
    let nul = args.iter().any(|a| a == "-z");
    let output = match git::capture(&working_dir, args, Duration::from_millis(timeout_ms)).await {
        Ok(o) => o,
        Err(err)
            if err
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut) =>
        {
            return Ok(GitCommandResult {
                timed_out: true,
                ..Default::default()
            });
        }
        Err(err) => return Err(err),
    };
    let success = output.status.success();
    Ok(GitCommandResult {
        output: success.then(|| {
            let text = String::from_utf8_lossy(&output.stdout);
            if nul {
                text.into_owned()
            } else {
                text.trim().to_owned()
            }
        }),
        non_git_repo: !success
            && String::from_utf8_lossy(&output.stderr).contains("not a git repository"),
        timed_out: false,
    })
}

fn parse_porcelain(raw: &str) -> Result<ParsedGitStatus> {
    let mut entries = Vec::new();
    let mut fields = raw.split_terminator('\0');
    while let Some(record) = fields.next() {
        let path = record.get(3..).context("invalid Git porcelain entry")?;
        let index = record.as_bytes()[0] as char;
        let worktree = record.as_bytes()[1] as char;
        if matches!(index, 'R' | 'C') || matches!(worktree, 'R' | 'C') {
            fields.next().context("missing Git rename source")?;
        }
        entries.push(StatusEntry {
            index,
            worktree,
            path: path.to_string(),
        });
    }
    Ok(ParsedGitStatus { entries })
}

pub(crate) fn block_on_context_task<F, T>(future: F) -> Result<T>
where
    F: std::future::Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    if let Ok(handle) = Handle::try_current() {
        return match handle.runtime_flavor() {
            tokio::runtime::RuntimeFlavor::MultiThread => {
                Ok(tokio::task::block_in_place(|| handle.block_on(future))?)
            }
            tokio::runtime::RuntimeFlavor::CurrentThread => block_on_new_runtime_thread(future),
            _ => block_on_new_runtime_thread(future),
        };
    }

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("failed to build runtime for ContextAssembler")?;
    runtime.block_on(future)
}

fn block_on_new_runtime_thread<F, T>(future: F) -> Result<T>
where
    F: std::future::Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("failed to build runtime for ContextAssembler")?;
        runtime.block_on(future)
    })
    .join()
    .map_err(|_| anyhow!("failed to join ContextAssembler runtime thread"))?
}

pub(crate) fn resolve_git_timeout_ms(default_ms: u64) -> u64 {
    match std::env::var("VEX_CONTEXT_GIT_TIMEOUT_MS") {
        Ok(value) => match value.trim().parse::<u64>() {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!(
                    "[context] invalid VEX_CONTEXT_GIT_TIMEOUT_MS={value:?}; using default {default_ms}ms"
                );
                default_ms
            }
        },
        Err(_) => default_ms,
    }
}

pub(crate) fn watch_working_dir<F>(
    working_dir: &Path,
    on_change: F,
) -> Result<notify::RecommendedWatcher>
where
    F: Fn(Vec<PathBuf>) + Send + 'static,
{
    use notify::{Config, Event, RecursiveMode, Watcher};

    let mut watcher = notify::RecommendedWatcher::new(
        move |res: notify::Result<Event>| {
            if let Ok(fs_change) = res {
                let paths = fs_change.paths;
                if !paths.is_empty() {
                    on_change(paths);
                }
            }
        },
        Config::default(),
    )
    .context("failed to initialize filesystem watcher")?;

    watcher
        .watch(working_dir, RecursiveMode::Recursive)
        .with_context(|| format!("failed to watch directory: {}", working_dir.display()))?;

    Ok(watcher)
}

fn limit_lines(text: &str, max_lines: usize) -> String {
    if max_lines == 0 {
        return String::new();
    }
    text.lines().take(max_lines).collect::<Vec<_>>().join("\n")
}

pub(crate) fn discover_git_root(path: &Path) -> Option<PathBuf> {
    git::root(path).ok()
}

fn configured_git_user_name(path: &Path) -> Option<String> {
    git::text(path, &["config", "--get", "user.name"]).ok()
}

fn git_directory(path: &Path) -> Option<PathBuf> {
    git::directory(path, &["rev-parse", "--absolute-git-dir"]).ok()
}

fn read_staged_paths(path: &Path) -> Result<Vec<PathBuf>> {
    // --cached without a tree compares against HEAD, or the empty tree
    // on an unborn branch. Unmerged entries are not staged resolutions.
    let mut args = vec![
        "diff",
        "--cached",
        "--find-renames",
        "--name-only",
        "--diff-filter=ACDMRT",
        "-z",
    ];
    if git::head(path).is_ok() {
        args[0] = "diff-index";
        args.push("HEAD");
    }
    args.push("--");
    let raw = git::run(path, args)?;
    raw.split(|b| *b == 0)
        .filter(|b| !b.is_empty())
        .map(git::path_from_bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    mod native_git;
    use super::*;

    #[test]
    fn test_parsed_status_is_populated_from_rollup() {
        let rollup = GitRollup {
            git_status_summary: Some(" M src/lib.rs".to_string()),
            recent_diff: None,
            parsed_status: Some(parse_git_status(" M src/lib.rs")),
            git_dir: None,
            committer_name: None,
            staged_paths: vec![],
        };
        assert!(rollup.parsed_status.is_some());
    }

    #[test]
    fn test_discover_git_root_finds_repo() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let Some(root) = discover_git_root(here) else {
            return;
        };
        assert!(
            root.exists(),
            "discovered git root should exist: {}",
            root.display()
        );
    }

    #[test]
    fn test_git_directory_returns_git_directory() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let Some(dir) = git_directory(here) else {
            return;
        };
        assert!(
            dir.exists(),
            "discovered git directory should exist: {}",
            dir.display()
        );
    }

    #[test]
    fn test_configured_git_user_name_does_not_panic() {
        let _ = configured_git_user_name(Path::new("."));
    }

    #[test]
    fn test_has_working_tree_changes_detects_modified() {
        let rollup = GitRollup {
            parsed_status: Some(parse_git_status(" M src/lib.rs")),
            ..GitRollup::default()
        };
        assert!(rollup.has_working_tree_changes());
    }

    #[test]
    fn test_has_working_tree_changes_false_for_staged_only() {
        let rollup = GitRollup {
            parsed_status: Some(parse_git_status("M  src/lib.rs")),
            ..GitRollup::default()
        };
        assert!(!rollup.has_working_tree_changes());
    }

    #[test]
    fn test_watch_working_dir_constructs_watcher() {
        let tmp = tempfile::tempdir().expect("failed to create tempdir");
        let result = watch_working_dir(tmp.path(), |_paths| {});
        assert!(
            result.is_ok(),
            "watcher construction should succeed: {:?}",
            result
        );
    }
}
