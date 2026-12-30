use crate::config::SearchConfig;
use crate::tools::index::{self, IndexChunk};
use anyhow::Result;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

// Keep four interleaved workspaces warm without retaining every project opened
// by a long-running server. An evicted index is rebuilt on the next lookup.
const CACHE_SIZE: usize = 4;
static CODEBASE_INDEX: OnceLock<Mutex<VecDeque<WorkspaceIndex>>> = OnceLock::new();

pub(super) struct WorkspaceIndex {
    root: PathBuf,
    exclude: Vec<String>,
    max_file_size: usize,
    chunks: Arc<Vec<IndexChunk>>,
}

pub(super) fn cache() -> &'static Mutex<VecDeque<WorkspaceIndex>> {
    CODEBASE_INDEX.get_or_init(Default::default)
}

pub(super) fn search_index(root: &Path, config: &SearchConfig) -> Result<Arc<Vec<IndexChunk>>> {
    load_index(root, &config.exclude, config.max_file_size, false)
}

fn load_index(
    root: &Path,
    exclude: &[String],
    max_file_size: usize,
    rebuild: bool,
) -> Result<Arc<Vec<IndexChunk>>> {
    let root = root.canonicalize()?;
    let mut cache = cache()
        .lock()
        .map_err(|_| anyhow::anyhow!("codebase index lock poisoned"))?;
    let position = cache.iter().position(|entry| {
        entry.root == root && entry.exclude == exclude && entry.max_file_size == max_file_size
    });
    if let Some(entry) = position.and_then(|i| cache.remove(i))
        && !rebuild
    {
        let chunks = entry.chunks.clone();
        cache.push_front(entry);
        return Ok(chunks);
    }
    cache.truncate(CACHE_SIZE - 1);
    let chunks = Arc::new(index::build_index_filtered(&root, exclude, max_file_size));
    cache.push_front(WorkspaceIndex {
        root,
        exclude: exclude.to_vec(),
        max_file_size,
        chunks: chunks.clone(),
    });
    Ok(chunks)
}

pub(super) fn refresh_codebase_index(rel_path: &str, workspace_root: &Path, config: &SearchConfig) {
    let Some(indexes) = CODEBASE_INDEX.get() else {
        return;
    };
    let Ok(root) = workspace_root.canonicalize() else {
        return;
    };
    // A directory move changes every path under the destination. Rebuild
    // each view on demand so its own filters apply to the new paths.
    let invalidate = !config.enabled || root.join(rel_path.trim()).is_dir();
    if let Ok(mut cache) = indexes.lock() {
        if invalidate {
            cache.retain(|entry| entry.root != root);
            return;
        }
        // A write changes every view of this workspace, including views
        // with a different exclusion list or file size limit.
        for entry in cache.iter_mut().filter(|entry| entry.root == root) {
            index::update_index_filtered(
                Arc::make_mut(&mut entry.chunks),
                &root.join(rel_path),
                &root,
                &entry.exclude,
                entry.max_file_size,
            );
        }
    }
}

/// Inspect the existing default view. A rebuild here would conceal stale entries.
#[cfg(test)]
pub(crate) fn codebase_index_names_for_tests(root: &Path) -> Vec<String> {
    let root = root.canonicalize().unwrap();
    let config = SearchConfig::default();
    let views = cache().lock().unwrap();
    let view = views
        .iter()
        .find(|v| {
            v.root == root && v.exclude == config.exclude && v.max_file_size == config.max_file_size
        })
        .expect("expected a cached workspace view");
    view.chunks.iter().map(|chunk| chunk.name.clone()).collect()
}

#[cfg(test)]
pub(crate) fn rebuild_codebase_index_for_tests(root: &Path) {
    let config = SearchConfig::default();
    force_full_reindex_with_config(root, &config.exclude, config.max_file_size);
}

pub(crate) fn warm_codebase_index_with_config(
    workspace_root: &Path,
    search_config: &SearchConfig,
) -> Option<Arc<Vec<IndexChunk>>> {
    if !(search_config.enabled && search_config.auto_index) {
        return None;
    }

    load_index(
        workspace_root,
        &search_config.exclude,
        search_config.max_file_size,
        true,
    )
    .ok()
}

pub(crate) fn force_full_reindex_with_config(
    workspace_root: &Path,
    exclude: &[String],
    max_file_size: usize,
) -> usize {
    load_index(workspace_root, exclude, max_file_size, true).map_or(0, |chunks| chunks.len())
}

#[test]
fn cycling_four_workspaces_reuses_each_index() -> Result<()> {
    // Other tests share the process cache and can evict these views.
    const ISOLATED: &str = "VEX_TEST_FOUR_INDEX_VIEWS";
    if std::env::var_os(ISOLATED).is_none() {
        let output = std::process::Command::new(std::env::current_exe()?)
            .arg("cycling_four_workspaces_reuses_each_index")
            .env(ISOLATED, "1")
            .output()?;
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Ok(());
    }
    let config = SearchConfig::default();
    let mut views = Vec::new();
    for i in 0..4 {
        let root = tempfile::tempdir()?;
        std::fs::write(root.path().join("lib.rs"), format!("fn item_{i}() {{}}\n"))?;
        let view = search_index(root.path(), &config)?;
        assert!(!view.is_empty());
        views.push((root, view));
    }
    for (root, original) in views {
        let current = search_index(root.path(), &config)?;
        assert!(
            Arc::ptr_eq(&original, &current),
            "rebuilt {:?}",
            root.path()
        );
    }
    Ok(())
}
