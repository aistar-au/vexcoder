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
        let files = index::indexed_files(root, &key.exclude, key.max_file_size);
        let chunks = index::build_index_filtered(root, &key.exclude, key.max_file_size);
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

/// The index of this workspace, with every change that shows in the length or time of a file.
fn current(root: &Path, settings: &SearchConfig) -> Arc<Vec<IndexChunk>> {
    let key = Key::new(root, settings);
    let known = {
        let cache = cache();
        let known = cache.index.as_ref().filter(|index| index.key == key);
        known.map(|index| index.files.clone())
    };
    if let Some(known) = known {
        let files = index::indexed_files(root, &key.exclude, key.max_file_size);
        let changed = known.keys().chain(files.keys());
        let changed = changed.filter(|path| known.get(*path) != files.get(*path));
        let changed: BTreeSet<_> = changed.map(String::as_str).collect();
        let changed: Vec<_> = changed.into_iter().collect();
        if let Some(chunks) = renew(&key, root, settings, &changed) {
            return chunks;
        }
    }
    let build = Build::start(root, settings);
    let chunks = build.index.chunks.clone();
    build.publish();
    chunks
}

/// Reads these files again. Nothing when the index is that of another workspace by now.
fn renew(
    key: &Key,
    root: &Path,
    settings: &SearchConfig,
    paths: &[&str],
) -> Option<Arc<Vec<IndexChunk>>> {
    let mut cache = cache();
    if !paths.is_empty() {
        cache.generation += 1;
    }
    let index = cache.index.as_mut().filter(|index| index.key == *key)?;
    for path in paths {
        let full = root.join(path);
        let chunks = Arc::make_mut(&mut index.chunks);
        let (exclude, most) = (&settings.exclude, settings.max_file_size);
        index::update_index_filtered(chunks, &full, root, exclude, most);
        match std::fs::metadata(&full) {
            Ok(data) => {
                let stamp = (data.len(), data.modified().ok());
                index.files.insert((*path).into(), stamp);
            }
            Err(_) => {
                index.files.remove(*path);
            }
        }
    }
    Some(index.chunks.clone())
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
    // Every round reads at least one more file again. A file that keeps changing is left out.
    for _ in 0..3 {
        let stale = stale(root, settings, &chunks, &found);
        if stale.is_empty() {
            return (chunks, found);
        }
        let stale: Vec<_> = stale.iter().map(String::as_str).collect();
        let key = Key::new(root, settings);
        chunks = renew(&key, root, settings, &stale).unwrap_or_else(|| current(root, settings));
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

pub(super) fn refresh_codebase_index(
    rel_path: &str,
    workspace_root: &Path,
    search_config: &SearchConfig,
) {
    if search_config.enabled {
        let key = Key::new(workspace_root, search_config);
        renew(&key, workspace_root, search_config, &[rel_path.trim()]);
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
