//! The operating-system sandbox of a Git call in a leased worktree. Git and the hooks, filters and
//! helpers that it starts may write only what a commit in this worktree needs, and have no network.
//! Reads are not confined. The shared object store is read-only: new objects go to a folder of this
//! worktree, and the caller copies them to the store after the call.
use super::{GitRequest, GitSandbox};
use crate::runtime::{SandboxKind, WorktreeLease};
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use tokio::process::{Child, Command};

/// The sandbox that the session has configured. Without a supported one, Git is refused.
#[derive(Debug, Default)]
pub(crate) struct OsSandbox(pub(crate) SandboxKind);

impl GitSandbox for OsSandbox {
    fn supports_process_tree(&self, _: &GitRequest<'_>) -> bool {
        // The other kinds have no Git profile yet.
        self.0 == SandboxKind::MacosExec && cfg!(target_os = "macos")
    }

    fn spawn(&self, request: &GitRequest<'_>, command: Command) -> Result<Child> {
        ensure!(
            self.supports_process_tree(request),
            "no Git sandbox for this system"
        );
        let mut args = vec!["-p".into(), profile(request.lease)?.into()];
        args.push(command.as_std().get_program().to_owned());
        args.extend(command.as_std().get_args().map(ToOwned::to_owned));
        let exe = Path::new("/usr/bin/sandbox-exec");
        let mut command = super::process(exe, request.cwd, &args);
        let store = Store::of(request.lease)?;
        command.env("GIT_OBJECT_DIRECTORY", &store.private);
        command.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &store.shared);
        Ok(command.spawn()?)
    }
}

/// The two object folders of a leased worktree.
pub(super) struct Store {
    /// Where a call in the sandbox writes. It is in the worktree's admin folder.
    pub(super) private: PathBuf,
    /// The store that all worktrees of the repository read.
    pub(super) shared: PathBuf,
    pub(super) common: PathBuf,
}

impl Store {
    pub(super) fn of(lease: &WorktreeLease) -> Result<Self> {
        let common = dunce::canonicalize(&lease.common_dir)?;
        let private = admin_dir(lease, &common)?.join("vex-objects");
        match std::fs::create_dir(&private) {
            Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(error)?,
            _ => {}
        }
        // A link here could lead the caller to read or empty another folder.
        ensure!(
            std::fs::symlink_metadata(&private)?.is_dir(),
            "the object folder of the worktree is not a folder"
        );
        Ok(Self {
            private,
            shared: common.join("objects"),
            common,
        })
    }
}

/// The folder of the repository's common folder that holds this worktree's index and HEAD.
fn admin_dir(lease: &WorktreeLease, common: &Path) -> Result<PathBuf> {
    let link = std::fs::read_to_string(lease.path.join(".git"))?;
    let target = link
        .strip_prefix("gitdir: ")
        .context("not a linked worktree")?;
    let admin = dunce::canonicalize(lease.path.join(target.trim_end()))?;
    ensure!(
        admin.parent() == Some(&common.join("worktrees")),
        "the worktree points outside its repository"
    );
    // Another worktree's folder is in the same place, and it points to that worktree.
    let back = std::fs::read_to_string(admin.join("gitdir"))?;
    ensure!(
        dunce::canonicalize(admin.join(back.trim_end()))?
            == dunce::canonicalize(lease.path.join(".git"))?,
        "the worktree points to another worktree's folder"
    );
    Ok(admin)
}

fn quoted(path: &Path) -> Result<String> {
    let Some(text) = path.to_str() else {
        bail!("a sandbox path is not UTF-8");
    };
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Everything is denied but what is listed. A later rule takes precedence over an earlier one.
fn profile(lease: &WorktreeLease) -> Result<String> {
    let work = dunce::canonicalize(&lease.path)?;
    let common = dunce::canonicalize(&lease.common_dir)?;
    let admin = admin_dir(lease, &common)?;
    let objects = common.join("objects");
    let mut writes = vec![
        format!("(subpath {})", quoted(&work)?),
        format!("(subpath {})", quoted(&admin)?),
        "(literal \"/dev/null\")".into(),
    ];
    // The task's own branch and its log. Git may make their folders, but not move or remove them.
    let mut folders = Vec::new();
    for kept in ["refs/heads", "logs/refs/heads"] {
        let reference = common.join(kept).join(&lease.branch);
        let lock = common.join(kept).join(format!("{}.lock", lease.branch));
        writes.push(format!("(literal {})", quoted(&reference)?));
        writes.push(format!("(literal {})", quoted(&lock)?));
        for folder in reference.ancestors().skip(1).take_while(|at| *at != common) {
            folders.push(format!("(literal {})", quoted(folder)?));
        }
    }
    // A later call, in or out of the sandbox, finds its repository through these. Moving or
    // rewriting one could give that call other settings, so none of them may change.
    let mut fixed = Vec::new();
    for path in [
        work.clone(),
        work.join(".git"),
        admin.clone(),
        admin.join("commondir"),
        admin.join("gitdir"),
        admin.join("config.worktree"),
        admin.join("vex-objects"),
        objects.clone(),
    ] {
        fixed.push(format!("(literal {})", quoted(&path)?));
    }
    // The store can be in the worktree only by a strange layout. It stays read-only there too.
    fixed.push(format!("(subpath {})", quoted(&objects)?));
    Ok(format!(
        "(version 1)\n(deny default)\n(allow process*)\n(allow signal (target same-sandbox))\n\
         (allow file-read*)\n(allow sysctl-read)\n\
         (allow mach-lookup (global-name \"com.apple.system.opendirectoryd.libinfo\"))\n\
         (allow file-write* {})\n(allow file-write-create {})\n(deny file-write* {})\n",
        writes.join(" "),
        folders.join(" "),
        fixed.join(" ")
    ))
}

/// A command may write in its worktree and the temporary folder, and has no network. It may not
/// write the repository, its history or the leases, so a commit goes through the reviewed Git tools.
/// Reads are not confined.
pub(super) fn command_profile(lease: &WorktreeLease, state_dir: &Path) -> Result<String> {
    let work = dunce::canonicalize(&lease.path)?;
    let temporary = dunce::canonicalize(std::env::temp_dir())?;
    let mut kept = Vec::new();
    for path in [&lease.repository_root, &lease.common_dir, state_dir] {
        kept.push(format!(
            "(subpath {})",
            quoted(&dunce::canonicalize(path)?)?
        ));
    }
    Ok(format!(
        "(version 1)\n(deny default)\n(allow process*)\n(allow signal (target same-sandbox))\n\
         (allow file-read*)\n(allow sysctl-read)\n\
         (allow mach-lookup (global-name \"com.apple.system.opendirectoryd.libinfo\"))\n\
         (allow file-write* (subpath {}) (literal \"/dev/null\"))\n(deny file-write* {})\n\
         (allow file-write* (subpath {}))\n(deny file-write* (literal {}) (literal {}))\n",
        quoted(&temporary)?,
        kept.join(" "),
        quoted(&work)?,
        quoted(&work)?,
        quoted(&work.join(".git"))?
    ))
}
