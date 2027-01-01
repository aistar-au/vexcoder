//! The task owns the step order. The read ledger owns evidence of delivery.
use super::FileChecks;
use super::admission::{Admission, Binding};
use crate::tools::{ToolOperator, pulse_ledger::PulseLedger, source::Version};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeSet, ops::Range};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Readback {
    BetweenSteps,
    EachStep,
}

/// Positions refer to the admitted source. A partial edit can change byte
/// offsets, but rename_only preserves the line numbers of all occurrences.
pub(super) struct Step {
    pub(super) offsets: BTreeSet<usize>,
    first: usize,
    last: usize,
}

impl Step {
    pub(super) fn new(mut hits: impl Iterator<Item = (Range<usize>, usize)>) -> Result<Self> {
        let (span, first) = hits.next().context("Ordered step has no target")?;
        let mut offsets = BTreeSet::from([span.start]);
        let mut last = first;
        for (span, row) in hits {
            offsets.insert(span.start);
            last = row;
        }
        Ok(Self {
            offsets,
            first,
            last,
        })
    }

    fn required_read(&self, source: &str) -> Result<RequiredRead> {
        let mut lines = source.split_inclusive('\n');
        let start: usize = lines.by_ref().take(self.first - 1).map(str::len).sum();
        let end: usize = lines.take(self.last - self.first + 1).map(str::len).sum();
        let visible = source[start..start + end].trim_end_matches(['\r', '\n']);
        ensure!(!visible.is_empty(), "Missing verification lines");
        Ok(RequiredRead {
            remaining: start as u64..(start + visible.len()) as u64,
            offset: self.first,
            remind: true,
        })
    }
}

/// The outstanding byte range refers only to the verified post-edit version.
/// A subsequent write cannot start while that range is outstanding.
struct RequiredRead {
    remaining: Range<u64>,
    offset: usize,
    // Keep command output intact. A reminder not already on an edit result
    // belongs after the settled round.
    remind: bool,
}

#[derive(Default)]
pub(super) struct Order {
    pub(super) index: usize,
    waiting: Option<RequiredRead>,
}

impl Order {
    pub(super) fn take_reminder(&mut self) -> bool {
        self.waiting
            .as_mut()
            .is_some_and(|read| std::mem::take(&mut read.remind))
    }

    pub(super) fn pending(&self) -> bool {
        self.waiting.is_some()
    }

    pub(super) fn advance_write(&mut self, task: &Admission, ledger: &PulseLedger) -> Result<()> {
        let current = task
            .bindings
            .get(self.index)
            .context("All ordered edits are complete")?;
        ensure!(
            !self.pending(),
            "Write before the required verification read"
        );
        if !task.step_complete(ledger, self.index)? {
            return Ok(());
        }
        if self.index + 1 == task.bindings.len() && task.readback == Some(Readback::BetweenSteps) {
            self.index += 1;
        } else {
            let source = ledger.current(&current.file, &task.original[&current.file]);
            self.waiting = Some(task.steps[self.index].required_read(source)?);
        }
        Ok(())
    }

    fn read_notice(&self, task: &Admission) -> Option<String> {
        let offset = self.waiting.as_ref()?.offset;
        let file = &task.bindings[self.index].file;
        let limit = task.steps[self.index].last - offset + 1;
        let next = task
            .bindings
            .get(self.index + 1)
            .map(|b| {
                format!(
                    " Then rename `{}` to `{}` in {}.",
                    b.identifier, b.replacement, b.file
                )
            })
            .unwrap_or_default();
        Some(super::super::validation::bounded_notice(&format!(
            "Verify the changed lines with read_file on {file}, offset {offset}, limit {limit}. Finish reading them before continuing.{next}"
        )))
    }
}

impl FileChecks {
    pub(super) fn ordered_notice(&self) -> Option<String> {
        let order = self.order.as_ref()?;
        let binding = self.task.bindings.get(order.index)?;
        Some(
            order
                .read_notice(&self.task)
                .unwrap_or_else(|| edit_notice(binding)),
        )
    }

    pub(super) fn verification_notice(&self) -> Option<String> {
        self.order.as_ref()?.read_notice(&self.task)
    }

    pub(super) fn order_complete(&self) -> bool {
        self.order
            .as_ref()
            .is_none_or(|o| o.index == self.task.bindings.len())
    }

    /// Only a response to a request carrying the page can advance a step.
    /// An offered page in the same batch as a write is not evidence yet.
    pub(crate) fn accept_verification(
        &mut self,
        op: &ToolOperator,
        ledger: &PulseLedger,
    ) -> Result<()> {
        let Some(order) = self.order.as_mut() else {
            return Ok(());
        };
        let Some(read) = order.waiting.as_mut() else {
            return Ok(());
        };
        let file = &self.task.bindings[order.index].file;
        let path = op
            .existing_path(file)?
            .context("Verification file is missing")?
            .canonicalize()?;
        let source = ledger.current(file, &self.task.original[file]);
        let version = Version::of_bytes(source.as_bytes(), op.memory());
        let mut spans: Vec<_> = op
            .reads()
            .reads(&path, &version)
            .into_iter()
            .filter_map(|r| r.shown)
            .collect();
        spans.sort_unstable_by_key(|span| span.start);
        // Join only adjacent or overlapping bytes. If a page skips a
        // line, point the next reminder at the first uncovered line.
        let needed = &mut read.remaining;
        let start = needed.start;
        for span in spans {
            if span.contains(&needed.start) {
                needed.start = span.end.min(needed.end);
            }
        }
        read.offset += source.as_bytes()[start as usize..needed.start as usize]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        if needed.is_empty() {
            let changed = ledger.readback(op.working_dir(), &self.task.original)?;
            order.waiting = None;
            order.index += 1;
            self.ready = changed && self.failure.is_none() && self.order_complete();
        }
        Ok(())
    }
}

fn edit_notice(binding: &Binding) -> String {
    format!(
        "Complete the current step first. In {}, rename `{}` to `{}`.",
        binding.file, binding.identifier, binding.replacement
    )
}
