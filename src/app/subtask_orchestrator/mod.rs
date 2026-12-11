use anyhow::{Result, anyhow, bail};
use std::path::PathBuf;

use crate::agents::{AgentProfile, IsolationPolicy, TeamDefinition, TeamScheduler};
use crate::runtime::{
    JoinIndex, LiveJoinEntry, SessionTask, SessionTaskStatus, TaskDocumentCondenser, TaskState,
    WorktreeLeaseManager,
};

#[derive(Debug, Clone)]
pub struct TeamDecomposition {
    pub parent_task_id: String,

    pub session_task_ids: Vec<String>,

    pub scheduler: TeamScheduler,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinSummary {
    pub message_id: String,
    pub agent_id: String,
    pub summary: String,
    pub supersedes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct JoinOutcome {
    pub all_done: bool,

    pub completed: usize,

    pub failed: usize,

    pub cancelled: usize,

    pub summaries: Vec<JoinSummary>,
}

#[derive(Debug, Clone)]
pub struct SubtaskOrchestrator {
    state_dir: PathBuf,
    repository: PathBuf,
}

impl SubtaskOrchestrator {
    pub fn new(repository: impl Into<PathBuf>, state_dir: impl Into<PathBuf>) -> Self {
        Self {
            state_dir: state_dir.into(),
            repository: repository.into(),
        }
    }

    #[tracing::instrument(skip(self, team, agents, prompt))]
    pub fn schedule_team(
        &self,
        parent_task_id: &str,
        team: &TeamDefinition,
        agents: &[AgentProfile],
        prompt: &str,
    ) -> Result<TeamDecomposition> {
        if team.members.is_empty() {
            bail!("team '{}' has no members", team.name);
        }

        let parent_state_path = self.state_dir.join(format!("{parent_task_id}.json"));
        let mut parent_state = if parent_state_path.exists() {
            TaskState::load(&self.state_dir, parent_task_id)?
        } else {
            TaskState::new(parent_task_id.to_string())
        };

        let members_to_create: &[String] = match team.scheduler {
            TeamScheduler::FanOutJoin => &team.members,
            TeamScheduler::Sequential => &team.members[..1],
        };

        let lease_manager = WorktreeLeaseManager::new(&self.repository, &self.state_dir);
        let mut session_task_ids = Vec::with_capacity(members_to_create.len());
        let sequential = matches!(team.scheduler, TeamScheduler::Sequential);

        for member_name in members_to_create {
            let agent = find_agent(agents, member_name)?;
            let mut session_task =
                SessionTask::new(parent_task_id, member_name.as_str(), prompt, None);
            session_task.stamp_join_supersedes(&parent_state.session_tasks, sequential);
            let task_id = session_task.id.clone();

            if agent.isolation == IsolationPolicy::Worktree {
                let lease = lease_manager.lease_for_task(
                    &task_id,
                    Some(parent_task_id),
                    member_name,
                    &lease_manager.base_oid()?,
                )?;
                session_task.worktree_path = Some(lease.path);
            }

            session_task_ids.push(task_id);
            parent_state.add_session_task(session_task);
        }

        std::fs::create_dir_all(&self.state_dir)?;
        parent_state.save(&self.state_dir)?;

        Ok(TeamDecomposition {
            parent_task_id: parent_task_id.to_string(),
            session_task_ids,
            scheduler: team.scheduler,
        })
    }

    #[tracing::instrument(skip(self))]
    pub fn poll_fan_out_join(&self, parent_task_id: &str) -> Result<Option<JoinOutcome>> {
        let state = TaskState::load(&self.state_dir, parent_task_id)?;

        if state.session_tasks.is_empty() {
            return Ok(None);
        }

        let mut completed = 0usize;
        let mut failed = 0usize;
        let mut cancelled = 0usize;
        let mut summaries = Vec::new();

        for task in &state.session_tasks {
            match &task.lifecycle_state {
                SessionTaskStatus::Completed => {
                    completed += 1;
                    if let Some(summary) = &task.handoff_summary {
                        summaries.push(JoinSummary {
                            message_id: task.id.clone(),
                            agent_id: task.agent_id.clone(),
                            summary: summary.clone(),
                            supersedes: production_supersedes(task, &state.session_tasks),
                        });
                    }
                }
                SessionTaskStatus::Failed => {
                    failed += 1;
                }
                SessionTaskStatus::Cancelled => {
                    cancelled += 1;
                }
                _ => {
                    return Ok(None);
                }
            }
        }

        Ok(Some(JoinOutcome {
            all_done: true,
            completed,
            failed,
            cancelled,
            summaries,
        }))
    }

    #[tracing::instrument(skip(self, team, agents, prompt))]
    pub fn advance_sequential(
        &self,
        parent_task_id: &str,
        team: &TeamDefinition,
        agents: &[AgentProfile],
        prompt: &str,
    ) -> Result<Option<String>> {
        let mut parent_state = TaskState::load(&self.state_dir, parent_task_id)?;

        let mut next_member: Option<&str> = None;

        for member_name in &team.members {
            let existing = parent_state
                .session_tasks
                .iter()
                .find(|t| &t.agent_id == member_name);

            match existing {
                None => {
                    next_member = Some(member_name.as_str());
                    break;
                }
                Some(task) if task.lifecycle_state.is_live() => {
                    return Ok(None);
                }
                Some(_) => {}
            }
        }

        let member_name = match next_member {
            Some(name) => name,
            None => return Ok(None),
        };

        let agent = find_agent(agents, member_name)?;
        let lease_manager = WorktreeLeaseManager::new(&self.repository, &self.state_dir);
        let mut session_task = SessionTask::new(parent_task_id, member_name, prompt, None);
        session_task.stamp_join_supersedes(&parent_state.session_tasks, true);
        let task_id = session_task.id.clone();

        if agent.isolation == IsolationPolicy::Worktree {
            let lease = lease_manager.lease_for_task(
                &task_id,
                Some(parent_task_id),
                member_name,
                &lease_manager.base_oid()?,
            )?;
            session_task.worktree_path = Some(lease.path);
        }

        parent_state.add_session_task(session_task);
        parent_state.save(&self.state_dir)?;

        Ok(Some(task_id))
    }

    #[tracing::instrument(skip(self, outcome))]
    pub fn apply_join_outcome(
        &self,
        parent_task_id: &str,
        outcome: &JoinOutcome,
    ) -> Result<Vec<LiveJoinEntry>> {
        if outcome.summaries.is_empty() {
            return Ok(Vec::new());
        }
        let mut merge = JoinIndex::load_or_new(&self.state_dir, parent_task_id)?;
        for summary in &outcome.summaries {
            merge.post(
                &summary.message_id,
                &summary.agent_id,
                &summary.summary,
                &summary.supersedes,
            );
        }
        merge.save(&self.state_dir, parent_task_id)?;
        let live = merge.live_entries();
        let mut state = TaskState::load(&self.state_dir, parent_task_id)?;
        state.handoff_summary = Some(format_live_handoff(&live));
        state.touch();
        state.save(&self.state_dir)?;
        TaskDocumentCondenser::new().record_join_evidence(
            &self.state_dir,
            parent_task_id,
            &live,
        )?;
        Ok(live)
    }

    #[tracing::instrument(skip(self))]
    pub fn live_session_task_count(&self, parent_task_id: &str) -> Result<usize> {
        let state = TaskState::load(&self.state_dir, parent_task_id)?;
        Ok(state
            .session_tasks
            .iter()
            .filter(|t| t.lifecycle_state.is_live())
            .count())
    }

    #[tracing::instrument(skip(self, team))]
    pub fn is_team_schedule_exhausted(
        &self,
        parent_task_id: &str,
        team: &TeamDefinition,
    ) -> Result<bool> {
        let state = TaskState::load(&self.state_dir, parent_task_id)?;
        let exhausted = team.members.iter().all(|member_name| {
            state
                .session_tasks
                .iter()
                .any(|t| &t.agent_id == member_name && !t.lifecycle_state.is_live())
        });
        Ok(exhausted)
    }
}

fn find_agent<'a>(agents: &'a [AgentProfile], name: &str) -> Result<&'a AgentProfile> {
    agents
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| anyhow!("agent '{}' not found in provided agent list", name))
}

fn production_supersedes(task: &SessionTask, all: &[SessionTask]) -> Vec<String> {
    // Spawn already stamps `SessionTask.supersedes` via `stamp_join_supersedes`.
    // This poll-time union is a backward-compat fallback for pre-migration
    // sidecars whose `supersedes` deserialized as empty (`#[serde(default)]`).
    // For tasks spawned through the current path the extra ids are already
    // present and `ids.contains` short-circuits.
    let mut ids = task.supersedes.clone();
    let Some(index) = all.iter().position(|candidate| candidate.id == task.id) else {
        return ids;
    };
    for prior in &all[..index] {
        if prior.lifecycle_state != SessionTaskStatus::Completed {
            continue;
        }
        if prior.handoff_summary.is_none() {
            continue;
        }
        if prior.agent_id == task.agent_id && !ids.contains(&prior.id) {
            ids.push(prior.id.clone());
        }
    }
    ids
}

fn format_live_handoff(entries: &[LiveJoinEntry]) -> String {
    entries
        .iter()
        .map(|entry| {
            if entry.agent_id.is_empty() {
                entry.body.clone()
            } else {
                format!("[{}]: {}", entry.agent_id, entry.body)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests;
