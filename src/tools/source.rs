//! Reads files in pieces of a fixed size. A file is never taken into memory because it is long.
use anyhow::{Context, Result, bail};
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use xxhash_rust::xxh3::Xxh3;

pub(crate) const PIECE: usize = 64 * 1024;
/// A file up to this length is compared byte by byte, a longer one by its digest.
const SMALL: usize = 64 * 1024;
/// A file that changes in each of so many reads is refused.
const ATTEMPTS: usize = 3;

/// What a file had in it. Length and time of a file do not tell that it is the same.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Version {
    Bytes(Arc<[u8]>),
    Digest { len: u64, digest: u128 },
}

impl std::fmt::Debug for Version {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bytes(bytes) => write!(out, "Bytes({})", bytes.len()),
            Self::Digest { len, digest } => write!(out, "Digest({len}, {digest:032x})"),
        }
    }
}

impl Version {
    /// `go_on` is asked before every piece.
    #[cfg(test)]
    pub(crate) fn of(path: &Path, go_on: &dyn Fn() -> Result<()>) -> Result<Self> {
        stable(path, |file| Self::read(file, go_on))
    }

    pub(crate) fn read(file: &mut impl Read, go_on: &dyn Fn() -> Result<()>) -> Result<Self> {
        let mut start = Vec::new();
        file.by_ref()
            .take(SMALL as u64 + 1)
            .read_to_end(&mut start)?;
        if start.len() <= SMALL {
            return Ok(Self::Bytes(start.into()));
        }
        let mut digest = Xxh3::new();
        digest.update(&start);
        let mut len = start.len() as u64;
        let mut piece = start;
        piece.resize(PIECE, 0);
        loop {
            go_on()?;
            let count = file.read(&mut piece)?;
            if count == 0 {
                let digest = digest.digest128();
                return Ok(Self::Digest { len, digest });
            }
            digest.update(&piece[..count]);
            len += count as u64;
        }
    }

    /// What it keeps in memory.
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        match self {
            Self::Bytes(bytes) => bytes.len(),
            Self::Digest { .. } => 0,
        }
    }
}

/// The start of a file.
pub(crate) struct Head {
    pub(crate) bytes: Vec<u8>,
    /// Nothing follows.
    pub(crate) whole: bool,
}

pub(crate) fn head(path: &Path, most: usize) -> Result<Head> {
    stable(path, |file| {
        let mut bytes = Vec::new();
        file.take(most as u64 + 1).read_to_end(&mut bytes)?;
        let whole = bytes.len() <= most;
        bytes.truncate(most);
        Ok(Head { bytes, whole })
    })
}

/// Reads a file that is the same before and after. It is no promise about a writer that is fast
/// enough to leave length and time as they were in between.
pub(crate) fn stable<T>(path: &Path, read: impl Fn(&mut File) -> Result<T>) -> Result<T> {
    for _ in 0..ATTEMPTS {
        let mut file = File::open(path).context("Failed to read file")?;
        let before = file.metadata()?;
        let result = read(&mut file);
        let after = file.metadata()?;
        // The name can lead to another file by now.
        let named = std::fs::metadata(path);
        if same(&before, &after) && named.is_ok_and(|named| same(&before, &named)) {
            return result;
        }
    }
    bail!("The file changed while it was read. Read it again.")
}

fn same(one: &Metadata, other: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (one.dev(), one.ino(), one.ctime(), one.ctime_nsec())
            != (other.dev(), other.ino(), other.ctime(), other.ctime_nsec())
        {
            return false;
        }
    }
    one.len() == other.len() && one.modified().ok() == other.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_version_tells_of_a_change_anywhere_in_a_long_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long");
        let version = || Version::of(&path, &|| Ok(())).unwrap();
        for len in [0, 1, SMALL, SMALL + 1, 3 * PIECE + 7] {
            let mut bytes = vec![b'a'; len];
            std::fs::write(&path, &bytes).unwrap();
            let before = version();
            assert_eq!(before, version());
            assert_eq!(before.held(), if len <= SMALL { len } else { 0 });
            for at in [0, len / 2, len.saturating_sub(1)] {
                if len > 0 {
                    bytes[at] = b'b';
                    std::fs::write(&path, &bytes).unwrap();
                    assert_ne!(before, version(), "{len} at {at}");
                    bytes[at] = b'a';
                }
            }
        }
    }

    #[test]
    fn a_file_that_changes_while_it_is_read_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        std::fs::write(&path, "1").unwrap();
        let reads = Cell::new(0);
        let read = |last: usize| {
            reads.set(0);
            stable(&path, |file| {
                reads.set(reads.get() + 1);
                let mut text = String::new();
                file.read_to_string(&mut text)?;
                if reads.get() < last {
                    std::fs::write(&path, format!("{text}+")).unwrap();
                }
                Ok(text)
            })
        };
        assert_eq!(read(1).unwrap(), "1");
        assert_eq!(read(2).unwrap(), "1+");
        let error = read(usize::MAX).unwrap_err().to_string();
        assert!(
            error.contains("changed while it was read") && reads.get() == ATTEMPTS,
            "{error}"
        );
    }

    #[test]
    fn another_file_under_the_name_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let (path, other) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&path, "one").unwrap();
        std::fs::write(&other, "two").unwrap();
        let text = stable(&path, |file| {
            let mut text = String::new();
            file.read_to_string(&mut text)?;
            if other.exists() {
                std::fs::rename(&other, &path).unwrap();
            }
            Ok(text)
        });
        assert_eq!(text.unwrap(), "two");
    }

    #[test]
    fn a_long_read_can_be_stopped() {
        let stop = || bail!("stopped");
        let error = Version::read(&mut std::io::repeat(b'a'), &stop).unwrap_err();
        assert_eq!(error.to_string(), "stopped");
    }
}
