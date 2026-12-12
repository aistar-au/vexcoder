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

    pub(super) fn directory(&self) -> &Path {
        self._directory.path()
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
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            copy.set_permissions(std::fs::Permissions::from_mode(0o500))
                .await?;
        }
        // Reject wrappers before sending a credential. The independent pin
        // identifies the standalone build. The OS loader validates the image.
        let mut header = [0; 4];
        copy.read_exact(&mut header).await?;
        let native = if cfg!(windows) {
            header.starts_with(b"MZ")
        } else if cfg!(target_os = "macos") {
            matches!(
                u32::from_be_bytes(header),
                0xcffaedfe | 0xcafebabe | 0xcafebabf
            )
        } else {
            header == *b"\x7fELF"
        };
        ensure!(native, "expected a standalone native server");
        let mut hash = Sha256::new();
        hash.update(header);
        loop {
            let n = copy.read(&mut buffer).await?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        let actual: [u8; 32] = hash.finalize().into();
        ensure!(actual == *expected, "approved executable changed");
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
        let root_path = dunce::canonicalize(root.path()).unwrap();
        let source = root_path.join(format!("fixture{}", std::env::consts::EXE_SUFFIX));
        let code = root_path.join("fixture.rs");
        std::fs::write(&code, r#"fn main() { println!("approved"); }"#).unwrap();
        assert!(
            std::process::Command::new("rustc")
                .arg(&code)
                .arg("-o")
                .arg(&source)
                .status()
                .unwrap()
                .success()
        );
        let approved = std::fs::read(&source).unwrap();
        let digest = Sha256::digest(&approved).into();
        let verified = VerifiedExecutable::prepare(&source, &digest).await.unwrap();
        let launch = verified.path().to_owned();
        std::fs::rename(&source, root.path().join("old")).unwrap();
        std::fs::write(&source, b"#!/bin/sh\nprintf replaced\n").unwrap();
        assert_ne!(launch, source);
        assert_eq!(std::fs::read(&launch).unwrap(), approved);
        {
            let output = tokio::process::Command::new(&launch)
                .env_clear()
                .output()
                .await
                .unwrap();
            assert!(output.status.success());
            assert_eq!(output.stdout, b"approved\n");
            #[cfg(unix)]
            assert!(std::fs::metadata(&launch).unwrap().permissions().readonly());
        }
        #[cfg(windows)]
        assert!(std::fs::write(&launch, b"changed").is_err());
        drop(verified);
        assert!(!launch.exists());
    }

    #[tokio::test]
    async fn pinned_script_is_rejected_before_launch() {
        let root = tempfile::tempdir().unwrap();
        let source = dunce::canonicalize(root.path())
            .unwrap()
            .join("github-mcp-server");
        let script = b"#!/bin/sh\nexit 0\n";
        std::fs::write(&source, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        assert!(
            VerifiedExecutable::prepare(&source, &Sha256::digest(script).into())
                .await
                .is_err()
        );
    }
}
