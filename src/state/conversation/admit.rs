//! Lets a call that reads begin. In the whole process at most two of them run at the same time, and
//! only one when there is little room. The worker itself holds its place and its room until it
//! ends, also when nobody waits for its result any more.
use super::ConversationManager;
use super::admission::is_result_text;
use crate::api::client::is_readonly_tool;
use crate::tools::memory::{Memory, Room, WORK};
use crate::types::ApiMessage;
use crate::types::{Content, ContentBlock};
use anyhow::{Result, bail};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OwnedSemaphorePermit;

/// With less than this, old parts of files that only serve a cursor are let go.
const LITTLE: usize = 8 * WORK;

/// A place among the workers and the room for its buffers.
#[derive(Debug)]
pub(super) struct Admitted {
    // Fields drop in declaration order. Release the buffers before the permit
    // wakes a reader that may immediately reserve the same bytes.
    room: Room,
    _worker: OwnedSemaphorePermit,
}

impl Admitted {
    pub(super) fn keep(mut self, bytes: usize) -> Room {
        self.room.follow(bytes);
        self.room
    }
}

async fn wait(memory: &Memory) -> Result<Admitted> {
    let worker = Arc::clone(&memory.workers).acquire_owned().await?;
    if let Ok(room) = memory.take(WORK) {
        let _worker = worker;
        return Ok(Admitted { _worker, room });
    }
    // The other one gives its room back when it ends. The own place is free meanwhile, so two
    // that wait like this do not wait for each other.
    drop(worker);
    let _worker = Arc::clone(&memory.workers)
        .acquire_many_owned(memory.most_workers)
        .await?;
    let room = memory.take(WORK)?;
    Ok(Admitted { _worker, room })
}

impl ConversationManager {
    /// Nothing for a call that changes something. These run alone.
    pub(super) async fn admit(&self, name: &str, most: Duration) -> Result<Option<Admitted>> {
        if !is_readonly_tool(name) {
            return Ok(None);
        }
        let waiting = tokio::time::timeout(most, wait(self.tool_operator.memory()));
        tokio::select! {
            biased;
            admitted = waiting => match admitted {
                Ok(admitted) => admitted.map(Some),
                Err(_) => bail!(
                    "{name} did not start: for {}s other reads had not ended",
                    most.as_secs()
                ),
            },
            _ = self.cancel.cancelled() => {
                self.unless_cancelled().await;
                bail!("{name} did not start: the pulse was cancelled")
            }
        }
    }

    /// Only when there is a place and room right now.
    #[cfg(test)]
    pub(super) fn admit_now(&self, name: &str) -> Option<Admitted> {
        let memory = self.tool_operator.memory();
        if !is_readonly_tool(name) {
            return None;
        }
        let _worker = Arc::clone(&memory.workers).try_acquire_owned().ok()?;
        let room = memory.take(WORK).ok()?;
        Some(Admitted { _worker, room })
    }

    /// Counts the results that this conversation keeps: in the history, in the record of the task,
    /// of the last round, and the files for `/undo`.
    pub(super) fn count_results(&mut self) {
        let of_message = |message: &ApiMessage| match &message.content {
            Content::Text(text) if is_result_text(text) => text.capacity(),
            Content::Text(_) => 0,
            Content::Blocks(blocks) => {
                let sizes = blocks.iter().map(|block| match block {
                    ContentBlock::ToolResult { content, .. } => content.capacity(),
                    _ => 0,
                });
                sizes.sum()
            }
        };
        let history: usize = self.api_messages.iter().map(of_message).sum();
        let undo = self.undo_stack.iter();
        let undo = undo.filter_map(|point| point.previous_content.as_ref());
        let undo: usize = undo.map(Vec::capacity).sum();
        let bytes = history
            + self.recorded_results()
            + self.round.held()
            + undo
            + self.read_pages.known_bytes()
            + self.tool_operator.reads().incomplete_stats().1;
        self.kept.follow(bytes);
        if self.tool_operator.memory().free() < LITTLE {
            self.read_pages.drop_unused();
        }
    }
}
