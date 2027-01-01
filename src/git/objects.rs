//! Copies what a sandboxed call wrote into the shared object store. The copy is made by Git, which
//! names every object again from its bytes, so a file with a wrong name cannot enter the store.
use super::os_sandbox::Store;
use super::{TIMEOUT, checked, collect, process};
use anyhow::{Context, Result};
use std::ffi::OsString;
use std::process::Stdio;

/// Empties the worktree's own object folder into the shared store.
pub(super) async fn promote(store: &Store) -> Result<()> {
    // Alternates name folders whose objects would be listed as this worktree's.
    match std::fs::remove_dir_all(store.private.join("info")) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error)?,
        _ => {}
    }
    if std::fs::read_dir(&store.private)?.next().is_none() {
        return Ok(());
    }
    let git = which::which("git").context("Git executable missing")?;
    let own = |args: &[&str]| {
        let args: Vec<OsString> = args.iter().map(Into::into).collect();
        let mut command = process(&git, &store.common, &args);
        command.env("GIT_DIR", &store.common);
        command
    };
    let mut list = own(&[
        "cat-file",
        "--batch-all-objects",
        "--batch-check=%(objectname)",
    ]);
    list.env("GIT_OBJECT_DIRECTORY", &store.private);
    let names = checked(collect(list.spawn()?, TIMEOUT).await?)?;

    if !names.is_empty() {
        let mut pack = own(&["pack-objects", "--stdout", "-q", "--window=0"]);
        pack.env("GIT_OBJECT_DIRECTORY", &store.private);
        pack.stdin(Stdio::piped());
        let mut pack = pack.spawn()?;
        let mut asked = pack.stdin.take().context("Git stdin unavailable")?;
        let packed: Stdio = pack
            .stdout
            .take()
            .context("Git stdout unavailable")?
            .try_into()?;
        let mut unpack = own(&["unpack-objects", "-q"]);
        unpack.stdin(packed);
        let unpack = unpack.spawn()?;
        let ask = async move {
            tokio::io::AsyncWriteExt::write_all(&mut asked, &names).await?;
            drop(asked);
            let status = pack.wait().await?;
            anyhow::ensure!(status.success(), "native Git returned {status}");
            Ok(())
        };
        let (_, output) = tokio::time::timeout(TIMEOUT, async {
            tokio::try_join!(ask, collect(unpack, TIMEOUT))
        })
        .await
        .context("Git deadline expired")??;
        checked(output)?;
    }
    std::fs::remove_dir_all(&store.private)?;
    std::fs::create_dir(&store.private)?;
    Ok(())
}
