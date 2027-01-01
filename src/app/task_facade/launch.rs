//! Claim and run a queued task without changing the calling process's directory.
use super::with_delegate_lock;
use crate::batch_mode::{BatchResult, BatchRunOpts, run_batch};
use crate::config::Config;
use crate::runtime::{SessionTask, SessionTaskStatus, TaskState, TaskStatus, WorktreeLeaseManager};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub(super) fn verify(root: &Path, task: &SessionTask) -> Result<()> {
    let lease = task
        .original_lease
        .as_ref()
        .context("Missing original lease")?;
    ensure!(
        task.worktree_path.as_ref() == Some(&lease.path)
            && task.agent_id == lease.owner_id
            && lease.parent_task_id.as_ref() == Some(&task.parent_task_id)
            && task.id == lease.task_id
            && lease.lifecycle == crate::runtime::worktree_lease::LeaseLifecycle::Active,
        "The task does not own this lease"
    );
    let manager = WorktreeLeaseManager::new(root, TaskState::state_dir_from(root));
    ensure!(
        manager.load(&task.id)? == *lease,
        "The original lease changed"
    );
    Ok(())
}

pub(super) fn claim(root: &Path, id: &str) -> Result<SessionTask> {
    let dir = TaskState::state_dir_from(root);
    with_delegate_lock(&dir, || {
        let (mut state, task) = TaskState::find_session_task_in_saved_states(root, id)?
            .context("Unknown delegated task")?;
        ensure!(
            task.lifecycle_state == SessionTaskStatus::Pending && task.started_at.is_none(),
            "Task already started"
        );
        verify(root, &task)?;
        state.update_session_task_status(id, SessionTaskStatus::Running);
        state.save(&dir)?;
        Ok(task)
    })
}

fn finish(root: &Path, task: &SessionTask, status: &TaskStatus) -> Result<()> {
    let dir = TaskState::state_dir_from(root);
    with_delegate_lock(&dir, || -> Result<()> {
        let mut state = TaskState::load(&dir, &task.parent_task_id)?;
        let current = state
            .session_task_mut(&task.id)
            .context("Missing session task")?;
        ensure!(
            current.lifecycle_state == SessionTaskStatus::Running
                && current.original_lease == task.original_lease,
            "Task ownership or state changed during execution"
        );
        verify(root, current)?;
        let disposition = match status {
            TaskStatus::Completed => SessionTaskStatus::Completed,
            TaskStatus::Cancelled => SessionTaskStatus::Cancelled,
            _ => SessionTaskStatus::Failed,
        };
        current.set_handoff_summary(format!(
            "Task result: {status}. Worktree retained for review."
        ));
        current.transition_to(disposition);
        state.save(&dir)?;
        Ok(())
    })?;
    super::write_projection_rollup(root)?;
    Ok(())
}

/// Run one pending worktree task. Release remains a separate operation after review.
pub async fn run_delegated_task(config: &Config, id: &str) -> Result<BatchResult> {
    let root = &config.working_dir;
    ensure!(
        crate::git::Delegated::find(root).is_none(),
        "A delegated task cannot launch another task"
    );
    ensure!(
        config.mcp_servers.is_empty() && config.http_hooks.is_empty(),
        "External services require a separate grant"
    );
    let task = claim(root, id)?;
    let run = async {
        let lease = task
            .original_lease
            .as_ref()
            .context("Missing original lease")?;
        let mut local = config.clone();
        local.working_dir = lease.path.clone();
        local.force = false;
        local.notes_path = None;
        let mut state = TaskState::new(task.id.clone());
        state.agent_id = Some(task.agent_id.clone());
        state.parent_task_id = Some(task.parent_task_id.clone());
        state.worktree_path = task.worktree_path.clone();
        state.branch_name = Some(lease.branch.clone());
        let opts = BatchRunOpts {
            resume_state: Some(state),
            ..Default::default()
        };
        verify(root, &task)?;
        run_batch(task.prompt.clone(), opts, &local).await
    }
    .await;
    let status = run
        .as_ref()
        .map(|r| &r.status)
        .unwrap_or(&TaskStatus::Failed);
    finish(root, &task, status)?;
    run
}
