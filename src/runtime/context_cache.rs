//! The starts of the files that a question names, for the context of a pulse. A file is read each
//! time, and a kept excerpt is only used when the bytes are still the same: length, time and a
//! change event do not prove that.
use anyhow::{Result, bail};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::tools::memory::Room;
use crate::tools::{ToolOperator, source};

const MAX_CACHE_ENTRIES: usize = 64;
const MAX_CACHE_TOTAL_BYTES: usize = 2 * 1024 * 1024;
const MAX_CACHE_FILE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct CachedFileRead {
    pub(crate) content: String,
    /// The file goes on after `content`.
    pub(crate) limited: bool,
    pub(crate) cache_hit: bool,
}

/// The workspace, the file in it and how much of it is taken.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    root: PathBuf,
    path: PathBuf,
    max_bytes: usize,
}

#[derive(Debug)]
struct CacheEntry {
    bytes: Vec<u8>,
    content: String,
    limited: bool,
    last_access: u64,
    _room: Room,
}

impl CacheEntry {
    fn held(&self) -> usize {
        self.bytes.capacity() + self.content.capacity()
    }
}

#[derive(Debug, Default)]
struct ContextCache {
    entries: HashMap<Key, CacheEntry>,
    total_bytes: usize,
    next_access: u64,
}

impl ContextCache {
    fn remove(&mut self, key: &Key) {
        if let Some(removed) = self.entries.remove(key) {
            self.total_bytes -= removed.held();
        }
    }

    fn insert(&mut self, key: Key, entry: CacheEntry) {
        self.remove(&key);
        self.total_bytes += entry.held();
        self.entries.insert(key, entry);
        while self.entries.len() > MAX_CACHE_ENTRIES || self.total_bytes > MAX_CACHE_TOTAL_BYTES {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_access);
            let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
                break;
            };
            self.remove(&oldest);
        }
    }
}

fn global_context_cache() -> &'static Mutex<ContextCache> {
    static CONTEXT_CACHE: OnceLock<Mutex<ContextCache>> = OnceLock::new();
    CONTEXT_CACHE.get_or_init(|| Mutex::new(ContextCache::default()))
}

#[cfg(test)]
static CONTEXT_CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

/// At most `max_bytes` from the start of the file. No more than that is read of a long file.
pub(crate) fn read_cached_file(
    operator: &ToolOperator,
    path: &str,
    max_bytes: usize,
) -> Result<CachedFileRead> {
    // The path is resolved each time, so a link that leads somewhere else now is refused.
    let Some(resolved) = operator.existing_path(path)? else {
        bail!("Failed to read file");
    };
    if resolved.is_dir() {
        bail!("read_file expected a file path, got a directory: {path}");
    }
    let most = max_bytes.max(MAX_CACHE_FILE_BYTES);
    let head = source::head(&resolved, most)?;
    let key = Key {
        root: std::fs::canonicalize(operator.working_dir())?,
        path: std::fs::canonicalize(&resolved)?,
        max_bytes,
    };
    if !head.whole {
        let (content, _) = excerpt(&head.bytes, false, max_bytes)?;
        forget(&key);
        return Ok(CachedFileRead {
            content,
            limited: true,
            cache_hit: false,
        });
    }

    let mut cache = global_context_cache()
        .lock()
        .expect("context cache mutex poisoned");
    cache.next_access += 1;
    let last_access = cache.next_access;
    if let Some(entry) = cache.entries.get_mut(&key)
        && entry.bytes == head.bytes
    {
        entry.last_access = last_access;
        return Ok(CachedFileRead {
            content: entry.content.clone(),
            limited: entry.limited,
            cache_hit: true,
        });
    }
    cache.remove(&key);
    let (content, limited) = excerpt(&head.bytes, true, max_bytes)?;
    let read = CachedFileRead {
        content: content.clone(),
        limited,
        cache_hit: false,
    };
    // One long excerpt would push out all the others.
    if head.bytes.len() > MAX_CACHE_FILE_BYTES {
        return Ok(read);
    }
    let held = head.bytes.capacity() + content.capacity();
    let Ok(room) = operator.memory().take(held) else {
        return Ok(read);
    };
    let entry = CacheEntry {
        _room: room,
        bytes: head.bytes,
        content,
        limited,
        last_access,
    };
    cache.insert(key, entry);
    Ok(read)
}

fn forget(key: &Key) {
    let mut cache = global_context_cache()
        .lock()
        .expect("context cache mutex poisoned");
    cache.remove(key);
}

/// The text up to `max_bytes`, and whether something is left out.
fn excerpt(bytes: &[u8], whole: bool, max_bytes: usize) -> Result<(String, bool)> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        // The end of the read is in the middle of a character.
        Err(error) if !whole && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()])?
        }
        Err(_) => bail!("Failed to read file: it is not UTF-8 text"),
    };
    let (text, cut) = crate::runtime::text_util::truncate_head_bytes(text, max_bytes);
    Ok((text, cut || !whole))
}

#[cfg(test)]
pub(crate) fn reset_context_cache_for_tests() {
    *global_context_cache()
        .lock()
        .expect("context cache mutex poisoned") = ContextCache::default();
}

#[cfg(test)]
pub(crate) fn lock_context_cache_for_tests() -> std::sync::MutexGuard<'static, ()> {
    CONTEXT_CACHE_TEST_LOCK
        .lock()
        .expect("context cache test mutex poisoned")
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_CACHE_ENTRIES, MAX_CACHE_FILE_BYTES, lock_context_cache_for_tests,
        reset_context_cache_for_tests,
    };
    use crate::tools::ToolOperator;
    use filetime::{FileTime, set_file_mtime};
    use std::fs;

    const MOST: usize = 32_768;

    fn read_cached_file(files: &ToolOperator, path: &str) -> anyhow::Result<super::CachedFileRead> {
        super::read_cached_file(files, path, MOST)
    }

    /// The old length and the old time do not make a new text the old one.
    #[test]
    fn a_file_with_the_old_length_and_time_is_read_as_it_is_now() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("a.rs");
        let operator = ToolOperator::new(workspace.path().to_path_buf());
        let time = FileTime::from_unix_time(1, 0);
        for (text, replace) in [("alpha\n", false), ("bravo\n", false), ("delta\n", true)] {
            if replace {
                fs::write(workspace.path().join("new"), text).unwrap();
                fs::rename(workspace.path().join("new"), &path).unwrap();
            } else {
                fs::write(&path, text).unwrap();
            }
            set_file_mtime(&path, time).unwrap();
            let read = read_cached_file(&operator, "a.rs").unwrap();
            assert_eq!((read.content.as_str(), read.cache_hit), (text, false));
            assert!(read_cached_file(&operator, "a.rs").unwrap().cache_hit);
        }
        fs::rename(&path, workspace.path().join("b.rs")).unwrap();
        assert!(read_cached_file(&operator, "a.rs").is_err());
        let moved = read_cached_file(&operator, "b.rs").unwrap();
        assert_eq!(
            (moved.content.as_str(), moved.cache_hit),
            ("delta\n", false)
        );
        fs::remove_file(workspace.path().join("b.rs")).unwrap();
        assert!(read_cached_file(&operator, "b.rs").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_followed_to_where_it_leads_now() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let link = workspace.path().join("link.txt");
        for name in ["one.txt", "two.txt"] {
            fs::write(workspace.path().join(name), name).unwrap();
        }
        fs::write(outside.path().join("secret.txt"), "secret").unwrap();
        let operator = ToolOperator::new(workspace.path().to_path_buf());
        let lead = |to: std::path::PathBuf| {
            let _ = fs::remove_file(&link);
            std::os::unix::fs::symlink(to, &link).unwrap();
            read_cached_file(&operator, "link.txt").map(|read| read.content)
        };
        assert_eq!(lead(workspace.path().join("one.txt")).unwrap(), "one.txt");
        assert_eq!(lead(workspace.path().join("two.txt")).unwrap(), "two.txt");
        assert!(lead(outside.path().join("secret.txt")).is_err());
    }

    #[test]
    fn only_the_start_of_a_long_file_is_read() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("long.txt");
        let operator = ToolOperator::new(workspace.path().to_path_buf());
        // The limit is in the middle of a character, and what is far behind it is no text.
        let mut bytes = "é".repeat(MAX_CACHE_FILE_BYTES).into_bytes();
        bytes.insert(0, b'a');
        bytes.push(0xff);
        fs::write(&path, bytes).unwrap();
        for _ in 0..2 {
            let read = read_cached_file(&operator, "long.txt").unwrap();
            assert_eq!((read.content.len(), read.limited), (MOST - 1, true));
            assert!(!read.cache_hit);
        }
    }

    #[test]
    fn another_limit_makes_another_excerpt() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().unwrap();
        fs::write(workspace.path().join("a.txt"), "alpha").unwrap();
        let operator = ToolOperator::new(workspace.path().to_path_buf());
        let read = |most| super::read_cached_file(&operator, "a.txt", most).unwrap();
        assert_eq!(
            (read(5).content.as_str(), read(5).limited),
            ("alpha", false)
        );
        assert_eq!((read(2).content.as_str(), read(2).limited), ("al", true));
    }

    /// Nobody asks for so much today. It would leave no room for the others.
    #[test]
    fn a_long_excerpt_pushes_nothing_out_and_the_cache_takes_room() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().unwrap();
        let operator = ToolOperator::new(workspace.path().to_path_buf());
        fs::write(workspace.path().join("a.txt"), "alpha").unwrap();
        fs::write(workspace.path().join("long.txt"), "x".repeat(3 << 20)).unwrap();
        read_cached_file(&operator, "a.txt").unwrap();
        assert!(operator.memory().used() >= 10);
        for _ in 0..2 {
            let long = super::read_cached_file(&operator, "long.txt", 4 << 20).unwrap();
            assert_eq!((long.content.len(), long.cache_hit), (3 << 20, false));
        }
        assert!(read_cached_file(&operator, "a.txt").unwrap().cache_hit);
        reset_context_cache_for_tests();
        assert_eq!(operator.memory().used(), 0);
    }

    #[test]
    fn test_read_cached_file_hits_after_first_read() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().expect("tempdir");
        fs::write(workspace.path().join("note.txt"), "alpha\n").expect("write file");
        let operator = ToolOperator::new(workspace.path().to_path_buf());

        let first = read_cached_file(&operator, "note.txt").expect("first read");
        let second = read_cached_file(&operator, "note.txt").expect("second read");

        assert!(!first.cache_hit, "first read must miss the cache");
        assert!(second.cache_hit, "second read must hit the cache");
        assert_eq!(second.content, "alpha\n");
    }

    #[test]
    fn test_read_cached_file_invalidates_when_file_changes() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().expect("tempdir");
        let path = workspace.path().join("note.txt");
        fs::write(&path, "alpha\n").expect("write original file");
        set_file_mtime(&path, FileTime::from_unix_time(1, 0)).expect("set initial mtime");
        let operator = ToolOperator::new(workspace.path().to_path_buf());

        let first = read_cached_file(&operator, "note.txt").expect("first read");
        let second = read_cached_file(&operator, "note.txt").expect("second read");
        fs::write(&path, "bravo\n").expect("write updated file");
        set_file_mtime(&path, FileTime::from_unix_time(2, 0)).expect("set updated mtime");
        let third = read_cached_file(&operator, "note.txt").expect("third read");

        assert!(!first.cache_hit);
        assert!(second.cache_hit);
        assert!(
            !third.cache_hit,
            "changed file must invalidate the cache entry"
        );
        assert_eq!(third.content, "bravo\n");
    }

    #[test]
    fn test_read_cached_file_evicts_least_recently_used_entry() {
        let _lock = lock_context_cache_for_tests();
        reset_context_cache_for_tests();
        let workspace = tempfile::tempdir().expect("tempdir");
        let operator = ToolOperator::new(workspace.path().to_path_buf());

        for index in 0..=MAX_CACHE_ENTRIES {
            let name = format!("file-{index}.txt");
            fs::write(workspace.path().join(&name), format!("content {index}\n"))
                .expect("write cache fixture");
            let read = read_cached_file(&operator, &name).expect("populate cache entry");
            assert!(
                !read.cache_hit,
                "first read for {name} must miss before population"
            );
        }

        let reread = read_cached_file(&operator, "file-0.txt").expect("reread oldest entry");
        assert!(
            !reread.cache_hit,
            "oldest entry should be evicted once the cache exceeds its entry cap"
        );
    }
}
