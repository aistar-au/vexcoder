//! An active pulse opens its journal at the first mutating call. A missing
//! outcome leaves the dispatch visible to recovery even if the caller exits.
use super::{CheckedCall, ConversationManager, UnknownWrite, tool_requires_confirmation};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{fs::File, io::Write, path::Path, sync::Arc};
use tokio::sync::OnceCell;

#[derive(Default)]
pub(in crate::state::conversation) struct Journal(OnceCell<Arc<File>>);

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Dispatched,
    Succeeded,
    Failed,
    Unknown,
}

#[derive(Serialize)]
struct Record<'a> {
    call: &'a str,
    tool: &'a str,
    digest: String,
    state: State,
}

fn append(mut file: &File, mut bytes: Vec<u8>) -> Result<()> {
    bytes.push(b'\n');
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}

fn open(root: &Path, task: &str, pulse: usize) -> Result<Arc<File>> {
    ensure!(
        crate::agents::is_filesystem_safe(task),
        "Invalid task identifier"
    );
    let state = crate::runtime::TaskState::state_dir_from(root);
    let dir = state.join(format!("{task}.run"));
    let path = dir.join("effects");
    crate::tools::operator::policy::assert_durable_access(&path)?;
    // Check the storage directories before creating anything through a link.
    for folder in dir.ancestors().take(3) {
        match folder.symlink_metadata() {
            Ok(metadata) => ensure!(metadata.is_dir(), "Invalid task storage directory"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    std::fs::create_dir_all(dir)?;
    if let Ok(metadata) = path.symlink_metadata() {
        ensure!(metadata.is_file(), "Invalid effects file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(metadata.nlink() == 1, "Shared effects file");
        }
    }
    let mut options = File::options();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    fs2::FileExt::try_lock_exclusive(&file)?;
    append(
        &file,
        serde_json::to_vec(&serde_json::json!({"open":pulse}))?,
    )?;
    Ok(Arc::new(file))
}

impl ConversationManager {
    /// Record the checked arguments by digest before entering the tool and
    /// persist the outcome before a post-tool hook can change the return path.
    pub(super) async fn with_receipt<F>(
        &self,
        call: &CheckedCall,
        dispatch: F,
        limit: std::time::Duration,
    ) -> Result<String>
    where
        F: Future<Output = Result<String>>,
    {
        let Some(doc) = self
            .task_doc()
            .filter(|_| tool_requires_confirmation(call.name()))
        else {
            return dispatch.await;
        };
        let Some(pulse) = doc.active_pulse.as_ref() else {
            return dispatch.await;
        };
        let mut entry = Record {
            call: call.id(),
            tool: call.name(),
            digest: format!(
                "{:032x}",
                xxhash_rust::xxh3::xxh3_128(&serde_json::to_vec(call.input())?)
            ),
            state: State::Dispatched,
        };
        let prepare = async {
            let file = self
                .effects
                .0
                .get_or_try_init(|| async {
                    let root = self.tool_operator.working_dir().to_owned();
                    let id = doc.info.id.clone();
                    let number = pulse.turn_index + 1;
                    tokio::task::spawn_blocking(move || open(&root, &id, number)).await?
                })
                .await
                .context("Cannot open the task effects journal")?;
            save(file, &entry)
                .await
                .context("Cannot record the effect before the tool starts")?;
            Ok::<_, anyhow::Error>(file)
        };
        let file = tokio::time::timeout(limit, prepare)
            .await
            .context("The effects journal did not respond. The tool did not start.")??;
        self.unless_cancelled().await;
        let result = dispatch.await;
        entry.state = match &result {
            Ok(_) => State::Succeeded,
            Err(error) if error.is::<UnknownWrite>() => State::Unknown,
            Err(_) => State::Failed,
        };
        if !matches!(
            tokio::time::timeout(limit, save(file, &entry)).await,
            Ok(Ok(()))
        ) {
            return Err(anyhow::Error::new(UnknownWrite).context(
                "The tool started. Its result could not be recorded. Verify its effect before continuing."
            ));
        }
        result
    }
}

async fn save(file: &Arc<File>, record: &Record<'_>) -> Result<()> {
    let bytes = serde_json::to_vec(record)?;
    let file = Arc::clone(file);
    tokio::task::spawn_blocking(move || append(&file, bytes)).await?
}
