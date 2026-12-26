//! Source ordering, independent of the writer's position. Accepted positions
//! are contiguous, so checking a parent needs no growing frame-ID log.
use super::{strict_json, text_normaliser::MAX_ARGUMENT_BYTES};
use crate::runtime::{RuntimeEnvelope, RuntimeSignal};
use crate::state::{StreamBlock, ToolStatus};
use anyhow::{Result, ensure};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Default)]
pub(crate) struct EnvelopeCursor {
    task_id: String,
    pulse: u32,
    seq: u64,
    ended: bool,
    next_block: usize,
    open_blocks: HashSet<usize>,
    calls: HashMap<String, Call>,
    used_ids: HashSet<String>,
}

#[derive(Clone)]
struct Call {
    start: u64,
    name: String,
    status: ToolStatus,
    accepts_fragments: bool,
    fragments: String,
}

impl Call {
    fn closed_arguments(&self) -> Result<()> {
        if !self.fragments.is_empty() {
            let value = strict_json::parse(&self.fragments)?;
            ensure!(value.is_object(), "expected argument object");
        }
        Ok(())
    }
}

// Borrow the candidate only. No state or argument buffers change until all
// checks, including capacity for the resulting open set, have succeeded.
enum Change<'a> {
    Start,
    End,
    OpenBlock(usize),
    CloseBlock(usize),
    StartCall(&'a str, &'a str, bool),
    Arguments(&'a str, &'a str),
    Status(&'a str, &'a ToolStatus),
    FinishCall(&'a str),
    Failure,
    None,
}

impl EnvelopeCursor {
    pub(crate) fn finish(&self) -> Result<()> {
        ensure!(self.ended, "missing pulse_end");
        Ok(())
    }

    pub(crate) fn accept(&mut self, frame: &RuntimeEnvelope) -> Result<()> {
        let change = self.check(frame)?;
        let open = self.open_blocks.len() + self.calls.len();
        let reserved = match change {
            Change::End => 0,
            Change::StartCall(..) | Change::OpenBlock(_) => open + 3,
            Change::FinishCall(_) | Change::CloseBlock(_) | Change::Failure => open + 1,
            _ => open + 2,
        };
        ensure!(
            frame.seq < u64::MAX - u64::try_from(reserved)?,
            "sequence exhausted"
        );
        match change {
            Change::Start => {
                self.task_id.clone_from(&frame.task_id);
                self.pulse = frame.pulse;
                self.ended = false;
                self.next_block = 0;
            }
            Change::End => self.ended = true,
            Change::OpenBlock(index) => {
                self.open_blocks.insert(index);
                self.next_block += 1;
            }
            Change::CloseBlock(index) => {
                self.open_blocks.remove(&index);
            }
            Change::StartCall(id, name, accepts_fragments) => {
                self.used_ids.insert(id.into());
                self.calls.insert(
                    id.into(),
                    Call {
                        start: frame.seq,
                        name: name.into(),
                        status: ToolStatus::Pending,
                        accepts_fragments,
                        fragments: String::new(),
                    },
                );
            }
            Change::Arguments(id, delta) => self
                .calls
                .get_mut(id)
                .expect("checked call")
                .fragments
                .push_str(delta),
            Change::Status(id, status) => {
                let call = self.calls.get_mut(id).expect("checked call");
                call.status = status.clone();
                // The transition checked the complete object. No subsequent
                // state may receive more arguments.
                call.fragments = String::new();
            }
            Change::FinishCall(id) => {
                self.calls.remove(id);
            }
            Change::None | Change::Failure => {}
        }
        self.seq = frame.seq;
        Ok(())
    }

    fn check<'a>(&self, frame: &'a RuntimeEnvelope) -> Result<Change<'a>> {
        use RuntimeSignal::*;
        ensure!(
            frame.frame_id == format!("evt:{}:{}:{}", frame.task_id, frame.pulse, frame.seq),
            "invalid $.frame_id"
        );
        ensure!(
            self.seq == 0 || frame.task_id == self.task_id,
            "changed $.task_id"
        );
        if matches!(frame.signal, PulseStart { .. }) {
            ensure!(
                frame.seq == 1 && frame.parent_frame_id.is_none(),
                "invalid pulse_start"
            );
            ensure!(
                self.seq == 0 || (self.ended && self.pulse.checked_add(1) == Some(frame.pulse)),
                "out of order $.pulse"
            );
            return Ok(Change::Start);
        }
        ensure!(
            self.seq != 0 && !self.ended && frame.pulse == self.pulse,
            "outside active pulse"
        );
        ensure!(
            self.seq.checked_add(1) == Some(frame.seq),
            "out of order $.seq"
        );
        let parent = frame
            .parent_frame_id
            .as_deref()
            .map(|id| -> Result<u64> {
                let seq = id
                    .rsplit(':')
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                ensure!(
                    (1..frame.seq).contains(&seq)
                        && id == format!("evt:{}:{}:{seq}", self.task_id, self.pulse),
                    "invalid $.parent_frame_id"
                );
                Ok(seq)
            })
            .transpose()?;
        let call = |id: &str, name: Option<&str>| -> Result<&Call> {
            let Some(call) = self.calls.get(id) else {
                anyhow::bail!("unknown or closed $.signal.tool_call_id")
            };
            ensure!(parent == Some(call.start), "wrong call parent");
            ensure!(
                name.is_none_or(|name| name == call.name),
                "changed $.signal.tool_name"
            );
            Ok(call)
        };
        Ok(match &frame.signal {
            TranscriptBlockStart { index, block } => {
                ensure!(
                    *index == self.next_block && *index != usize::MAX,
                    "out of order $.signal.index"
                );
                ensure!(
                    matches!(
                        block,
                        StreamBlock::FinalText { .. } | StreamBlock::Thinking { .. }
                    ),
                    "expected text block"
                );
                Change::OpenBlock(*index)
            }
            TranscriptBlockDelta { index, .. } => {
                ensure!(self.open_blocks.contains(index), "delta outside block");
                Change::None
            }
            TranscriptBlockComplete { index } => {
                ensure!(self.open_blocks.contains(index), "closing inactive block");
                Change::CloseBlock(*index)
            }
            TranscriptBlockPhaseUpdated { index, .. } => {
                ensure!(*index < self.next_block, "unknown block");
                Change::None
            }
            ToolCallStarted {
                tool_call_id,
                tool_name,
                arguments,
                status,
                ..
            } => {
                ensure!(
                    !self.used_ids.contains(tool_call_id),
                    "reused $.signal.tool_call_id"
                );
                ensure!(*status == ToolStatus::Pending, "invalid initial status");
                let object = arguments
                    .as_object()
                    .ok_or_else(|| anyhow::anyhow!("expected argument object"))?;
                Change::StartCall(tool_call_id, tool_name, object.is_empty())
            }
            ToolCallArgumentsDelta {
                tool_call_id,
                tool_name,
                delta,
                invalid_json,
                arguments,
                status,
            } => {
                let pending = call(tool_call_id, tool_name.as_deref())?;
                ensure!(
                    pending.accepts_fragments && !invalid_json && !delta.is_empty(),
                    "invalid argument delta"
                );
                ensure!(
                    pending.status == ToolStatus::Pending && *status == ToolStatus::Pending,
                    "arguments after approval"
                );
                ensure!(
                    pending.fragments.len() + delta.len() <= MAX_ARGUMENT_BYTES,
                    "tool_arguments_too_large"
                );
                if let Some(snapshot) = arguments {
                    let text = format!("{}{delta}", pending.fragments);
                    ensure!(
                        snapshot.is_object() && strict_json::parse(&text)? == *snapshot,
                        "inconsistent $.signal.arguments"
                    );
                }
                Change::Arguments(tool_call_id, delta)
            }
            ToolCallStatusUpdated {
                tool_call_id,
                status,
            } => {
                use ToolStatus::*;
                let pending = call(tool_call_id, None)?;
                ensure!(
                    matches!(
                        (&pending.status, status),
                        (Pending, WaitingApproval | Executing | Cancelled)
                            | (WaitingApproval, Executing | Cancelled)
                            | (Executing, Cancelled)
                    ),
                    "invalid call status transition"
                );
                pending.closed_arguments()?;
                Change::Status(tool_call_id, status)
            }
            ToolCallCompleted {
                tool_call_id,
                tool_name,
                ..
            }
            | ToolCallFailed {
                tool_call_id,
                tool_name,
                ..
            } => {
                call(tool_call_id, tool_name.as_deref())?.closed_arguments()?;
                Change::FinishCall(tool_call_id)
            }
            PulseEnd { .. } => {
                ensure!(
                    self.calls.is_empty() && self.open_blocks.is_empty(),
                    "pulse_end with open calls or blocks"
                );
                Change::End
            }
            Error {
                recoverable: false, ..
            }
            | MaxTurnsReached { .. } => Change::Failure,
            _ => Change::None,
        })
    }
}

#[cfg(test)]
mod tests;
