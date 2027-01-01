#[cfg(test)]
pub(crate) mod git;

use crate::runtime::tokio::sync::{Mutex as AsyncMutex, MutexGuard as AsyncMutexGuard};
use std::sync::{Arc, Mutex};

pub struct EnvLock {
    inner: AsyncMutex<()>,
}

impl EnvLock {
    pub const fn new() -> Self {
        Self {
            inner: AsyncMutex::const_new(()),
        }
    }

    pub fn blocking_lock(&self) -> EnvLockGuard<'_> {
        let guard = self.inner.blocking_lock();
        EnvLockGuard { guard }
    }

    pub async fn lock(&self) -> EnvLockGuard<'_> {
        let guard = self.inner.lock().await;
        EnvLockGuard { guard }
    }
}

impl Default for EnvLock {
    fn default() -> Self {
        Self::new()
    }
}

pub struct EnvLockGuard<'a> {
    guard: AsyncMutexGuard<'a, ()>,
}

impl EnvLockGuard<'_> {
    #[allow(unsafe_code)]
    pub fn set_var(&self, key: &str, value: impl AsRef<std::ffi::OsStr>) {
        let _ = &self.guard;
        unsafe { std::env::set_var(key, value) }
    }

    #[allow(unsafe_code)]
    pub fn remove_var(&self, key: &str) {
        let _ = &self.guard;
        unsafe { std::env::remove_var(key) }
    }
}

pub static ENV_LOCK: EnvLock = EnvLock::new();

pub struct EnvRestore<'a> {
    _guard: &'a EnvLockGuard<'a>,
    key: &'static str,
    value: Option<String>,
}

impl<'a> EnvRestore<'a> {
    pub fn capture(guard: &'a EnvLockGuard<'a>, key: &'static str) -> Self {
        Self {
            _guard: guard,
            key,
            value: std::env::var(key).ok(),
        }
    }
}

impl Drop for EnvRestore<'_> {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        match &self.value {
            Some(value) => unsafe { std::env::set_var(self.key, value) },
            None => unsafe { std::env::remove_var(self.key) },
        }
    }
}

/// A state folder for a test that points `VEX_STATE_DIR` at it. Tests that run beside it in the
/// same process read that variable too, and can still be writing there when it ends. So the
/// folder is not removed.
pub(crate) struct LastingDir(std::path::PathBuf);

impl LastingDir {
    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

pub(crate) fn lasting_dir() -> LastingDir {
    LastingDir(tempfile::tempdir().expect("a state folder").keep())
}

/// RAII guard that acquires `ENV_LOCK`, sets one or more env vars, and restores
/// their previous values on drop. Avoids the scattered lock + set + restore
/// triple in tests that touch a single env region.
///
/// # Example
/// ```ignore
/// let _env = TempEnv::set("VEX_STATE_DIR", temp.path())
///     .also_set("VEX_MODEL_URL", "http://localhost:8080/v1");
/// ```
pub struct TempEnv {
    _guard: EnvLockGuard<'static>,
    originals: Vec<(&'static str, Option<String>)>,
}

impl TempEnv {
    /// Acquires `ENV_LOCK`, records the current value of `key`, and sets it.
    pub fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        let guard = ENV_LOCK.blocking_lock();
        let original = std::env::var(key).ok();
        guard.set_var(key, value);
        Self {
            _guard: guard,
            originals: vec![(key, original)],
        }
    }

    /// Sets an additional var under the same lock, returning `self` for chaining.
    pub fn also_set(mut self, key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        let original = std::env::var(key).ok();
        self._guard.set_var(key, value);
        self.originals.push((key, original));
        self
    }
}

impl Drop for TempEnv {
    fn drop(&mut self) {
        for (key, original) in &self.originals {
            match original {
                Some(v) => self._guard.set_var(key, v),
                None => self._guard.remove_var(key),
            }
        }
    }
}

pub fn test_set_var(lock: &EnvLockGuard<'_>, key: &str, value: impl AsRef<std::ffi::OsStr>) {
    lock.set_var(key, value)
}

pub fn test_remove_var(lock: &EnvLockGuard<'_>, key: &str) {
    lock.remove_var(key)
}

/// Shared type for recording HTTP request bodies in test servers.
/// A single `Arc<Mutex<Vec<serde_json::Value>>>` is cloned into the server's
/// axum state, and the original handle is kept by the test for post-run assertions.
pub type RequestLog = Arc<Mutex<Vec<serde_json::Value>>>;

/// Spawn an ephemeral axum server bound to a random loopback port.
/// Returns the join handle and the bound `SocketAddr` for URL construction.
/// Call `.abort()` on the handle after the test's assertions are complete.
///
/// # Example
/// ```ignore
/// let log: RequestLog = Arc::new(Mutex::new(vec![]));
/// let (server, addr) = spawn_axum_server(
///     Router::new().route("/api", post(handler)).with_state(log.clone())
/// ).await;
/// // ... make requests to format!("http://{addr}/api") ...
/// server.abort();
/// ```
pub async fn spawn_axum_server(
    router: axum::Router,
) -> (tokio::task::JoinHandle<()>, std::net::SocketAddr) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    (handle, addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_env_sets_and_restores_on_drop() {
        {
            let _t = TempEnv::set("VEX_TEMP_ENV_A", "alpha").also_set("VEX_TEMP_ENV_B", "beta");
            assert_eq!(std::env::var("VEX_TEMP_ENV_A").as_deref(), Ok("alpha"));
            assert_eq!(std::env::var("VEX_TEMP_ENV_B").as_deref(), Ok("beta"));
        }
        assert!(std::env::var("VEX_TEMP_ENV_A").is_err());
        assert!(std::env::var("VEX_TEMP_ENV_B").is_err());
    }

    #[test]
    fn test_env_helpers_allow_locked_mutation() {
        let env_lock = ENV_LOCK.blocking_lock();
        let _guard = EnvRestore::capture(&env_lock, "VEX_TEST_SUPPORT_LOCK_REQUIRED");

        test_set_var(&env_lock, "VEX_TEST_SUPPORT_LOCK_REQUIRED", "1");
        assert_eq!(
            std::env::var("VEX_TEST_SUPPORT_LOCK_REQUIRED").as_deref(),
            Ok("1")
        );

        test_remove_var(&env_lock, "VEX_TEST_SUPPORT_LOCK_REQUIRED");
        assert!(std::env::var("VEX_TEST_SUPPORT_LOCK_REQUIRED").is_err());
    }
}

/// Count range reads and successful edit writes only while a fixture owns the canonical path.
/// Other tests can read files concurrently without sharing a global count.
pub(crate) mod reads {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex};

    #[derive(Default)]
    struct Activity {
        reads: usize,
        edits: usize,
    }

    static ACTIVE: LazyLock<Mutex<HashMap<PathBuf, Activity>>> = LazyLock::new(Default::default);

    pub(crate) fn observe(path: &Path) {
        let Ok(path) = path.canonicalize() else {
            return;
        };
        if let Some(count) = ACTIVE.lock().unwrap().get_mut(&path) {
            count.reads += 1;
        }
    }

    pub(crate) fn observe_edit(canonical_path: &Path) {
        if let Some(count) = ACTIVE.lock().unwrap().get_mut(canonical_path) {
            count.edits += 1;
        }
    }

    pub(crate) struct Count(PathBuf);
    impl Count {
        pub(crate) fn start(path: &Path) -> Self {
            let path = path.canonicalize().unwrap();
            ACTIVE
                .lock()
                .unwrap()
                .insert(path.clone(), Activity::default());
            Self(path)
        }
        pub(crate) fn get(&self) -> usize {
            ACTIVE.lock().unwrap()[&self.0].reads
        }
        pub(crate) fn edits(&self) -> usize {
            ACTIVE.lock().unwrap()[&self.0].edits
        }
    }
    impl Drop for Count {
        fn drop(&mut self) {
            ACTIVE.lock().unwrap().remove(&self.0);
        }
    }
}

pub(crate) use crate::runtime::{
    AcceptedFrame, EditLoopOutcome, ModelBackendKind, RuntimeEnvelope, RuntimeSignal, TaskInfo,
    TaskStatus, ValidationResult,
    context::RuntimeContext,
    edit_loop::EditLimit,
    mode::RuntimeMode,
    task_run::{Replay, TaskRun},
};

tokio::task_local! {
    pub(crate) static PARITY_INPUT: (u64, crate::runtime::timestamp::UtcTimestamp);
}
