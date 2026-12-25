use crate::config::SearchConfig;
use crate::tools::ToolOperator;
use crate::tools::index::{self, IndexChunk, Stamp};
use crate::tools::search::{self, SearchResult};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What an index was made of. Another workspace or other settings need another one.
#[derive(Clone, PartialEq, Eq)]
struct Key {
    root: PathBuf,
    exclude: Vec<String>,
    max_file_size: usize,
}

impl Key {
    fn new(root: &Path, settings: &SearchConfig) -> Self {
        Self {
            root: std::fs::canonicalize(root).unwrap_or_else(|_| root.into()),
            exclude: settings.exclude.clone(),
            max_file_size: settings.max_file_size,
        }
    }
}

struct Index {
    key: Key,
    files: BTreeMap<String, Stamp>,
    chunks: Arc<Vec<IndexChunk>>,
}

/// One index for the process, that of the workspace that was searched last.
struct Cache {
    index: Option<Index>,
    /// Counts what makes an index that is being built too old to be kept.
    generation: u64,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache {
    index: None,
    generation: 0,
});

fn cache() -> MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An index that is not kept yet. It is built without the lock.
pub(crate) struct Build {
    index: Index,
    generation: u64,
}

impl Build {
    fn start(root: &Path, settings: &SearchConfig) -> Self {
        let generation = {
            let mut cache = cache();
            cache.generation += 1;
            cache.generation
        };
        let key = Key::new(root, settings);
        let mut chunks = Vec::new();
        let (exclude, most) = (&key.exclude, key.max_file_size);
        let files = index::scan_files(root, exclude, most, &BTreeMap::new(), &mut chunks);
        let index = Index {
            key,
            files,
            chunks: Arc::new(chunks),
        };
        Self { index, generation }
    }

    /// Whether it is kept. It is not when another build began or a file changed since its start.
    fn publish(self) -> bool {
        let mut cache = cache();
        let newest = cache.generation == self.generation;
        if newest {
            cache.index = Some(self.index);
        }
        newest
    }
}

/// The index of this workspace as its files are now. Every file is read, since length and time do
/// not tell of every change, and only the changed ones are parsed. No lock is held meanwhile.
fn current(root: &Path, settings: &SearchConfig) -> Arc<Vec<IndexChunk>> {
    let key = Key::new(root, settings);
    let known = {
        let cache = cache();
        let known = cache.index.as_ref().filter(|index| index.key == key);
        known.map(|index| (index.files.clone(), index.chunks.clone(), cache.generation))
    };
    let Some((known, mut chunks, generation)) = known else {
        let build = Build::start(root, settings);
        let chunks = build.index.chunks.clone();
        build.publish();
        return chunks;
    };
    let mut renewed = Vec::new();
    let (exclude, most) = (&key.exclude, key.max_file_size);
    let files = index::scan_files(root, exclude, most, &known, &mut renewed);
    if files == known {
        return chunks;
    }
    let same = |chunk: &IndexChunk| known.get(&chunk.path) == files.get(&chunk.path);
    let mut all: Vec<_> = chunks.iter().filter(|chunk| same(chunk)).cloned().collect();
    all.extend(renewed);
    // As after a build: by path, and in a file from its start.
    all.sort_by(|one, other| one.path.cmp(&other.path));
    chunks = Arc::new(all);
    let mut cache = cache();
    // Somebody else was faster. What was found here is right for this search all the same.
    if cache.generation == generation {
        cache.generation += 1;
        let chunks = chunks.clone();
        cache.index = Some(Index { key, files, chunks });
    }
    chunks
}

/// The hits of a search with the index that they are from. The source of every hit is compared
/// with its file, since a change can leave length and time as they were.
pub(super) fn search_index(
    files: &ToolOperator,
    settings: &SearchConfig,
    query: &str,
    most: Option<usize>,
) -> (Arc<Vec<IndexChunk>>, Vec<SearchResult>) {
    let root = files.working_dir();
    let mut chunks = current(root, settings);
    let mut found = search::codebase_search(query, &chunks, most);
    // A file can change right after it was read. One that keeps changing is left out.
    for _ in 0..3 {
        let stale = stale(root, settings, &chunks, &found);
        if stale.is_empty() {
            return (chunks, found);
        }
        chunks = current(root, settings);
        found = search::codebase_search(query, &chunks, most);
    }
    let stale = stale(root, settings, &chunks, &found);
    found.retain(|hit| !stale.contains(&hit.path));
    (chunks, found)
}

/// The files with a hit that say something else now.
pub(super) fn stale(
    root: &Path,
    settings: &SearchConfig,
    chunks: &[IndexChunk],
    found: &[SearchResult],
) -> BTreeSet<String> {
    let paths: BTreeSet<_> = found.iter().map(|hit| hit.path.as_str()).collect();
    let changed = paths.into_iter().filter(|path| {
        let mut now = Vec::new();
        let (exclude, most) = (&settings.exclude, settings.max_file_size);
        index::update_index_filtered(&mut now, &root.join(path), root, exclude, most);
        !now.iter()
            .eq(chunks.iter().filter(|chunk| chunk.path == *path))
    });
    changed.map(String::from).collect()
}

/// A tool changed a file. The next search finds that by itself. An index that is being built now may
/// have the old text, so it is not kept.
pub(super) fn note_changed_file(search_config: &SearchConfig) {
    if search_config.enabled {
        cache().generation += 1;
    }
}

#[cfg(test)]
pub(crate) fn rebuild_codebase_index_for_tests(workspace_root: &Path) {
    rebuild(workspace_root, &SearchConfig::default());
}

#[cfg(test)]
pub(crate) fn clear_codebase_index_for_tests() {
    cache().index = None;
}

#[cfg(test)]
pub(crate) fn codebase_index_names_for_tests() -> Vec<String> {
    let cache = cache();
    let chunks = cache.index.iter().flat_map(|index| index.chunks.iter());
    chunks.map(|chunk| chunk.name.clone()).collect()
}

#[cfg(test)]
pub(crate) fn start_build_for_tests(root: &Path, settings: &SearchConfig) -> Build {
    Build::start(root, settings)
}

#[cfg(test)]
impl Build {
    pub(crate) fn publish_for_tests(self) -> bool {
        self.publish()
    }
}

/// Takes the lock that a file tool needs after its write and before it returns. The lock is free
/// again when the sender is dropped.
#[cfg(test)]
pub(crate) fn hold_codebase_index_for_tests() -> std::sync::mpsc::Sender<()> {
    let (held, is_held) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _index = cache();
        held.send(()).unwrap();
        let _ = released.recv();
    });
    is_held.recv().unwrap();
    release
}

fn rebuild(workspace_root: &Path, settings: &SearchConfig) -> usize {
    let build = Build::start(workspace_root, settings);
    let count = build.index.chunks.len();
    build.publish();
    count
}

pub(crate) fn warm_codebase_index_with_config(
    workspace_root: &Path,
    search_config: &SearchConfig,
) -> Option<usize> {
    let wanted = search_config.enabled && search_config.auto_index;
    wanted.then(|| rebuild(workspace_root, search_config))
}

pub(crate) fn force_full_reindex_with_config(
    workspace_root: &Path,
    exclude: &[String],
    max_file_size: usize,
) -> usize {
    let settings = SearchConfig {
        exclude: exclude.to_vec(),
        max_file_size,
        ..SearchConfig::default()
    };
    rebuild(workspace_root, &settings)
}
