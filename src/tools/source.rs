//! Reads files in pieces of a fixed size. A file is never taken into memory because it is long.
use super::memory::{Memory, Room};
use anyhow::{Context, Result, bail};
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use xxhash_rust::xxh3::{Xxh3, xxh3_128};

pub(crate) const PIECE: usize = 64 * 1024;
/// A file up to this length is compared byte by byte, a longer one by its digest.
const SMALL: usize = 64 * 1024;
/// A file that changes in each of so many reads is refused.
const ATTEMPTS: usize = 3;

/// What a file had in it. Length and time of a file do not tell that it is the same.
#[derive(Clone)]
pub(crate) enum Version {
    Bytes(Arc<Kept>),
    Digest { len: u64, digest: u128 },
}

/// All bytes of a small file. The room is given back with the last copy.
pub(crate) struct Kept {
    bytes: Box<[u8]>,
    _room: Room,
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bytes(one), Self::Bytes(other)) => one.bytes == other.bytes,
            // One of them was made when there was no room for the bytes.
            _ => self.digest() == other.digest(),
        }
    }
}

impl Eq for Version {}

impl std::fmt::Debug for Version {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bytes(kept) => write!(out, "Bytes({})", kept.bytes.len()),
            Self::Digest { len, digest } => write!(out, "Digest({len}, {digest:032x})"),
        }
    }
}

impl Version {
    /// Bytes already charged to the task while a reference keeps this version.
    #[cfg(test)]
    pub(crate) fn retained(&self) -> usize {
        match self {
            Self::Bytes(kept) => kept.bytes.len(),
            Self::Digest { .. } => 0,
        }
    }

    /// `go_on` is asked before every piece.
    pub(crate) fn of(path: &Path, memory: &Memory, go_on: &dyn Fn() -> Result<()>) -> Result<Self> {
        stable(path, |file| Self::read(file, memory, go_on))
    }

    pub(crate) fn read(
        file: &mut impl Read,
        memory: &Memory,
        go_on: &dyn Fn() -> Result<()>,
    ) -> Result<Self> {
        let mut version = Versioner::default();
        let mut piece = vec![0; PIECE];
        loop {
            go_on()?;
            match file.read(&mut piece)? {
                0 => return Ok(std::mem::take(&mut version).finish(memory)),
                count => version.update(&piece[..count]),
            }
        }
    }

    /// Of a text that is in memory.
    pub(crate) fn of_bytes(bytes: &[u8], memory: &Memory) -> Self {
        let mut version = Versioner::default();
        version.update(bytes);
        version.finish(memory)
    }

    /// A short name for the model. It proves nothing.
    pub(crate) fn name(&self) -> String {
        format!("{:08x}", self.digest().1 as u32)
    }

    fn digest(&self) -> (u64, u128) {
        match self {
            Self::Bytes(kept) => (kept.bytes.len() as u64, xxh3_128(&kept.bytes)),
            Self::Digest { len, digest } => (*len, *digest),
        }
    }
}

/// Makes a version while the file goes by.
#[derive(Default)]
pub(crate) struct Versioner {
    /// All of it, as long as it is small.
    small: Vec<u8>,
    long: Option<Box<Xxh3>>,
    len: u64,
}

impl Versioner {
    pub(crate) fn update(&mut self, piece: &[u8]) {
        self.len += piece.len() as u64;
        if let Some(digest) = &mut self.long {
            digest.update(piece);
        } else if self.small.len() + piece.len() <= SMALL {
            self.small.extend_from_slice(piece);
        } else {
            let mut digest = Box::new(Xxh3::new());
            digest.update(&std::mem::take(&mut self.small));
            digest.update(piece);
            self.long = Some(digest);
        }
    }

    /// The bytes are kept when there is room for them.
    pub(crate) fn finish(self, memory: &Memory) -> Version {
        let len = self.len;
        let digest = match self.long {
            Some(digest) => digest.digest128(),
            None => match memory.take(self.small.len()) {
                Ok(room) => {
                    let bytes = self.small.into();
                    return Version::Bytes(Arc::new(Kept { bytes, _room: room }));
                }
                Err(_) => xxh3_128(&self.small),
            },
        };
        Version::Digest { len, digest }
    }
}

/// Reads a file that is the same before and after. It is no promise about a writer that is fast
/// enough to leave length and time as they were in between.
pub(crate) fn stable<T>(
    path: &Path,
    read: impl Fn(&mut super::measurement::Measured<'_>) -> Result<T>,
) -> Result<T> {
    for _ in 0..ATTEMPTS {
        // Opening a pipe would wait for somebody who writes.
        let named = std::fs::metadata(path).context("Failed to read file")?;
        if !named.is_file() {
            bail!("Failed to read file: it is no regular file");
        }
        let mut file = File::open(path).context("Failed to read file")?;
        let before = file.metadata()?;
        let result = read(&mut super::measurement::Measured(&mut file));
        let after = file.metadata()?;
        // The name can lead to another file by now.
        #[cfg(windows)]
        let named = {
            let Ok(current) = File::open(path) else {
                continue;
            };
            if file_id(&file)? != file_id(&current)? {
                continue;
            }
            current.metadata()
        };
        #[cfg(not(windows))]
        let named = std::fs::metadata(path);
        if same(&before, &after) && named.is_ok_and(|named| same(&before, &named)) {
            return result;
        }
    }
    bail!("The file changed while it was read. Read it again.")
}

// Keep both handles open while comparing the volume and 128-bit file ID.
// The stable Metadata API here exposes neither part of that identity.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(super) fn file_id(file: &File) -> std::io::Result<[u64; 3]> {
    use std::os::windows::io::{AsRawHandle, RawHandle};

    const FILE_ID_INFO_CLASS: i32 = 18;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(
            file: RawHandle,
            class: i32,
            buffer: *mut std::ffi::c_void,
            bytes: u32,
        ) -> i32;
    }

    let mut id = [0_u64; 3];
    // SAFETY: The borrowed file keeps the handle valid. FILE_ID_INFO consists of
    // a u64 and 16 bytes. The aligned buffer is writable for the entire call.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FILE_ID_INFO_CLASS,
            id.as_mut_ptr().cast(),
            std::mem::size_of_val(&id) as u32,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(id)
}

pub(super) fn same(one: &Metadata, other: &Metadata) -> bool {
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
        let memory = Memory::default();
        let version = || Version::of(&path, &memory, &|| Ok(())).unwrap();
        for len in [0, 1, SMALL, SMALL + 1, 3 * PIECE + 7] {
            let mut bytes = vec![b'a'; len];
            std::fs::write(&path, &bytes).unwrap();
            let before = version();
            assert_eq!(before, version());
            assert_eq!(matches!(before, Version::Bytes(_)), len <= SMALL);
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
        let [path, other, last] = ["a", "b", "c"].map(|name| dir.path().join(name));
        // Two replacements at one path, with identical lengths and modification times.
        let time = filetime::FileTime::from_unix_time(1_700_000_000, 0);
        for (name, bytes) in [(&path, b"one"), (&other, b"two"), (&last, b"end")] {
            std::fs::write(name, bytes).unwrap();
            filetime::set_file_mtime(name, time).unwrap();
        }
        let reads = Cell::new(0);
        let bytes = stable(&path, |file| {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            let index = reads.get();
            assert_eq!(bytes, [b"one", b"two", b"end"][index].as_slice());
            reads.set(index + 1);
            if let Some(next) = [other.as_path(), last.as_path()].get(index) {
                std::fs::rename(next, &path)?;
                let named = std::fs::metadata(&path)?;
                assert_eq!(named.len(), file.metadata()?.len());
                assert_eq!(named.modified()?, file.metadata()?.modified()?);
            }
            Ok(bytes)
        });
        assert_eq!(bytes.unwrap(), b"end");
        assert_eq!(std::fs::read(path).unwrap(), b"end");
        assert_eq!(reads.get(), 3);
    }

    #[test]
    fn a_long_read_can_be_stopped() {
        let stop = || bail!("stopped");
        let error = Version::of(Path::new(file!()), &Memory::default(), &stop).unwrap_err();
        assert_eq!(error.to_string(), "stopped");
    }
}
