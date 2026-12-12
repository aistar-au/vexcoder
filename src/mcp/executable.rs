use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Keep the verified copy alive for the entire credential-bearing probe.
/// Trust the operator's temporary storage, never the source pathname after copying.
pub(super) struct VerifiedExecutable {
    #[cfg(windows)]
    _read_lock: tokio::fs::File,
    _directory: tempfile::TempDir,
    path: PathBuf,
}

impl VerifiedExecutable {
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) async fn prepare(source: &Path, expected: &[u8; 32]) -> Result<Self> {
        ensure!(
            source.is_absolute() && dunce::canonicalize(source)? == source,
            "invalid executable path"
        );
        let mut file = tokio::fs::File::open(source).await?;
        let metadata = file.metadata().await?;
        ensure!(metadata.is_file(), "expected a regular executable");
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                metadata.permissions().mode() & 0o111 != 0,
                "missing execute permission"
            );
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let directory = builder.prefix("vex-stdio-").tempdir()?;
        let path = directory.path().join(
            source
                .file_name()
                .ok_or_else(|| anyhow::anyhow!("missing executable name"))?,
        );
        let mut output = tokio::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .await?;
        let mut buffer = vec![0; 65536];
        loop {
            let n = file.read(&mut buffer).await?;
            if n == 0 {
                break;
            }
            output.write_all(&buffer[..n]).await?;
        }
        output.flush().await?;
        drop(output);
        let mut options = tokio::fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        options.share_mode(1); // FILE_SHARE_READ only. Deny write, rename and delete.
        let mut copy = options.open(&path).await?;
        let mut hash = Sha256::new();
        loop {
            let n = copy.read(&mut buffer).await?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        let actual: [u8; 32] = hash.finalize().into();
        ensure!(actual == *expected, "approved executable changed");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            copy.set_permissions(std::fs::Permissions::from_mode(0o500))
                .await?;
        }
        Ok(Self {
            #[cfg(windows)]
            _read_lock: copy,
            _directory: directory,
            path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn replacing_source_after_hash_cannot_change_the_launch_target() {
        let root = tempfile::tempdir().unwrap();
        let source = dunce::canonicalize(root.path()).unwrap().join("fixture");
        let approved = b"#!/bin/sh\nprintf approved\n";
        std::fs::write(&source, approved).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let digest = Sha256::digest(approved).into();
        let verified = VerifiedExecutable::prepare(&source, &digest).await.unwrap();
        let launch = verified.path().to_owned();
        std::fs::rename(&source, root.path().join("old")).unwrap();
        std::fs::write(&source, b"#!/bin/sh\nprintf replaced\n").unwrap();
        assert_ne!(launch, source);
        assert_eq!(std::fs::read(&launch).unwrap(), approved);
        #[cfg(unix)]
        {
            let output = tokio::process::Command::new(&launch)
                .env_clear()
                .output()
                .await
                .unwrap();
            assert!(output.status.success());
            assert_eq!(output.stdout, b"approved");
        }
        #[cfg(windows)]
        assert!(std::fs::write(&launch, b"changed").is_err());
        drop(verified);
        assert!(!launch.exists());
    }
}
