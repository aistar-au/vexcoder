//! Operator-initiated, read-only checks. No login, account switch or Git mutation.
use super::{Running, collect, process};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

mod scope;
#[cfg(all(test, unix))]
use scope::{Approval, Binding, verify};
pub use scope::{Operation, Scope};
#[cfg(all(test, unix))]
mod tests;

const HOST: &str = "github.com";
const LIMIT: Duration = Duration::from_secs(10);
type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("Install Git and check PATH")]
    Git,
    #[error("Install gh and run gh auth login or set GH_TOKEN")]
    Missing,
    #[error("Use github.com and check GH_HOST")]
    Host,
    #[error("Check absent or expired credentials with gh auth login or set GH_TOKEN")]
    Auth,
    #[error("Check the approved account and active gh identity")]
    Account,
    #[error("Check the approved repository and read permission")]
    Repository,
    #[error("Obtain approval for the exact task and operation")]
    Denied,
    #[error("Request cancelled")]
    Cancelled,
    #[error("Check connectivity and retry the bounded probe")]
    Probe,
    #[error("Use an approved local stdio server and a supported personal access token")]
    Transport,
}

#[derive(Default)]
pub(crate) struct Tools {
    git: Option<PathBuf>,
    gh: Option<PathBuf>,
    host: Option<std::ffi::OsString>,
    environment: Option<fn(&str) -> Option<std::ffi::OsString>>,
}

impl Tools {
    pub(crate) fn local() -> Self {
        Self {
            git: which::which("git").ok(),
            gh: which::which("gh").ok(),
            host: std::env::var_os("GH_HOST"),
            environment: Some(|name| std::env::var_os(name)),
        }
    }

    fn host(&self) -> Result<String> {
        if self.host.as_ref().is_some_and(|h| h != HOST) {
            return Err(Failure::Host);
        }
        Ok(HOST.into())
    }

    fn credential(&self) -> Option<(&'static str, std::ffi::OsString)> {
        let lookup = self.environment?;
        ["GH_TOKEN", "GITHUB_TOKEN"]
            .into_iter()
            .find_map(|key| lookup(key).filter(|v| !v.is_empty()).map(|v| (key, v)))
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Result<Command> {
        self.host()?;
        let mut cmd = process(self.gh.as_deref().ok_or(Failure::Missing)?, cwd, &[]);
        cmd.args(args)
            .env("GH_HOST", HOST)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env_remove("GH_DEBUG")
            .env_remove("GH_FORCE_TTY");
        cmd.env_remove("GH_TOKEN").env_remove("GITHUB_TOKEN");
        if let Some((key, value)) = self.credential() {
            cmd.env(key, value);
        }
        Ok(cmd)
    }

    async fn identity(&self, cwd: &Path, token: Option<&Secret>) -> Result<String> {
        // Non-JSON status must succeed. Check the effective API identity separately.
        for args in [
            &["auth", "status", "--active", "--hostname", HOST][..],
            &["api", "--hostname", HOST, "user", "--jq", ".login"],
        ] {
            let mut cmd = self.command(cwd, args)?;
            if let Some(secret) = token {
                cmd.env("GH_TOKEN", &secret.0).env_remove("GITHUB_TOKEN");
            }
            let out = probe(cmd, Failure::Auth).await?;
            if args[0] == "api" {
                let name = out.trim();
                if !identifier(name) || name.len() > 39 || name.contains(['.', '_']) {
                    return Err(Failure::Auth);
                }
                return Ok(name.to_owned());
            }
        }
        Err(Failure::Auth)
    }

    async fn token(&self, cwd: &Path) -> Result<Secret> {
        let mut cmd = self.command(cwd, &["auth", "token", "--hostname", HOST])?;
        let child = cmd
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Failure::Missing)?;
        let pid = child.id();
        let mut guard = Running(child, pid);
        let mut value = String::new();
        timeout(LIMIT, async {
            guard
                .0
                .stdout
                .take()
                .ok_or(Failure::Auth)?
                .take(1025)
                .read_to_string(&mut value)
                .await
                .map_err(|_| Failure::Auth)?;
            let status = guard.0.wait().await.map_err(|_| Failure::Auth)?;
            guard.1 = None;
            if !status.success() || value.trim().is_empty() {
                return Err(Failure::Auth);
            }
            Ok(())
        })
        .await
        .map_err(|_| Failure::Probe)??;
        if value.len() > 1024 {
            return Err(Failure::Transport);
        }
        let value = value.trim_end_matches(['\r', '\n']);
        let suffix = value
            .strip_prefix("ghp_")
            .or_else(|| value.strip_prefix("github_pat_"))
            .ok_or(Failure::Transport)?;
        if suffix.is_empty()
            || !suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Failure::Transport);
        }
        Ok(Secret(value.into()))
    }
}

// No Debug, Display or serialization. Only passed to a fixed child environment.
struct Secret(String);

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

async fn probe(mut command: Command, failed: Failure) -> Result<String> {
    let child = command.spawn().map_err(|_| failed)?;
    let output = collect(child, LIMIT).await.map_err(|_| Failure::Probe)?;
    if !output.status.success() {
        return Err(failed);
    }
    String::from_utf8(output.stdout).map_err(|_| failed)
}

async fn version(path: Option<&Path>, cwd: &Path, prefix: &str, error: Failure) -> Result<String> {
    let mut cmd = process(path.ok_or(error)?, cwd, &["--version".into()]);
    cmd.env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
    let output = probe(cmd, error).await?;
    let v = output
        .strip_prefix(prefix)
        .and_then(|s| s.split_whitespace().next())
        .ok_or(error)?;
    if v.len() > 64 || !v.starts_with(|c: char| c.is_ascii_digit()) || !identifier(v) {
        return Err(error);
    }
    Ok(v.into())
}

impl Tools {
    pub(crate) async fn discover(&self, cwd: &Path) -> [(&'static str, Result<String>); 4] {
        let source = self
            .credential()
            .map_or("gh configuration", |(name, _)| name);
        [
            (
                "Git version",
                version(self.git.as_deref(), cwd, "git version ", Failure::Git).await,
            ),
            (
                "gh version",
                version(self.gh.as_deref(), cwd, "gh version ", Failure::Missing).await,
            ),
            ("gh host", self.host()),
            (
                "gh authentication",
                self.identity(cwd, None)
                    .await
                    .map(|login| format!("{login} via {source}")),
            ),
        ]
    }
}
