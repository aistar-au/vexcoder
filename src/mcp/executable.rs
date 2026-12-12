use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::io::AsyncReadExt;

/// Verify the operator pin immediately before the path-based stdio launch.
/// The executable directory must remain under operator control.
pub(super) async fn verify(command: &str, expected: &[u8; 32]) -> Result<()> {
    let path = Path::new(command);
    ensure!(
        path.is_absolute() && dunce::canonicalize(path)? == path,
        "invalid executable path"
    );
    ensure!(
        tokio::fs::symlink_metadata(path).await?.is_file(),
        "expected a regular executable"
    );
    let mut file = tokio::fs::File::open(path).await?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 65536];
    loop {
        let n = file.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let actual: [u8; 32] = hash.finalize().into();
    ensure!(actual == *expected, "approved executable changed");
    Ok(())
}
