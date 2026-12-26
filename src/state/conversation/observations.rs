//! Test-only association between admission and the HTTP request it produces.
//! The workspace belongs to one fixture. Its private task ID is distinct from
//! the server task ID. Neither the observation nor its ordinal is a v1 event.
use super::ConversationManager;
use crate::api::ApiClient;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};

#[derive(Clone)]
pub(crate) struct Admission {
    pub task: String,
    pub pulse: usize,
    pub ordinal: usize,
    pub before: Vec<Value>,
    pub after: Vec<Value>,
    pub cut: Option<(usize, usize)>,
    pub request_id: String,
}

#[derive(Default)]
struct Session {
    client: Weak<ApiClient>,
    admissions: Vec<Admission>,
}

static ACTIVE: LazyLock<Mutex<HashMap<PathBuf, Session>>> = LazyLock::new(Default::default);

pub(crate) struct Capture(PathBuf);

impl Capture {
    pub fn start(path: &Path) -> Self {
        let old = ACTIVE
            .lock()
            .unwrap()
            .insert(path.into(), Session::default());
        assert!(old.is_none());
        Self(path.into())
    }

    pub fn finish(self) -> Vec<Admission> {
        let session = ACTIVE.lock().unwrap().remove(&self.0).unwrap();
        session.admissions
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        ACTIVE.lock().unwrap().remove(&self.0);
    }
}

fn messages(manager: &ConversationManager) -> Vec<Value> {
    manager
        .request_messages()
        .iter()
        .map(|m| serde_json::to_value(m).unwrap())
        .collect()
}

pub(super) fn before(manager: &ConversationManager) -> Option<Vec<Value>> {
    let active = ACTIVE
        .lock()
        .unwrap()
        .contains_key(manager.tool_operator.working_dir());
    active.then(|| messages(manager))
}

pub(super) fn admitted(
    manager: &ConversationManager,
    before: Option<Vec<Value>>,
    cut: Option<(usize, usize)>,
) {
    let Some(before) = before else { return };
    let after = messages(manager);
    let task = manager.task_doc().unwrap();
    let pulse = task.active_pulse.as_ref().unwrap().turn_index + 1;
    let mut active = ACTIVE.lock().unwrap();
    let Some(session) = active.get_mut(manager.tool_operator.working_dir()) else {
        return;
    };
    session.client = Arc::downgrade(&manager.client);
    session.admissions.push(Admission {
        task: task.info.id.clone(),
        pulse,
        ordinal: session.admissions.len() + 1,
        before,
        after,
        cut,
        request_id: String::new(),
    });
}

pub(crate) fn sending(client: &ApiClient, request_id: &str, payload: &Value) {
    let mut active = ACTIVE.lock().unwrap();
    if let Some(session) = active
        .values_mut()
        .find(|s| std::ptr::eq(s.client.as_ptr(), client))
    {
        let current = session.admissions.last_mut().unwrap();
        let exact =
            current.request_id.is_empty() && payload["messages"].as_array() == Some(&current.after);
        current.request_id = request_id.to_owned();
        drop(active);
        assert!(
            exact,
            "dispatch changed the admitted history or reused an admission"
        );
    }
}
