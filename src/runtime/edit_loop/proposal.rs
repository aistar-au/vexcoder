//! Compare a direct write with the scoped substitutions used by rename_only.
use super::FileChecks;
use super::admission::{Binding, Scope, parse};
use super::native::{Substitutions, add_rename};
use crate::tools::{
    ToolOperator,
    pulse_ledger::{ApprovedWrite, PulseLedger},
};
use anyhow::{Result, ensure};
use std::collections::BTreeSet;
use std::ops::Range;

impl FileChecks {
    pub(crate) fn rename_refusal(
        &self,
        op: &ToolOperator,
        ledger: &PulseLedger,
        writes: &[ApprovedWrite],
    ) -> Result<Option<String>> {
        // Admission requires rename_only for every binding. Other tasks
        // have no admission files.
        for write in writes {
            let (path, before, intended) = write.proposed_change();
            let Some(original) = self.baseline().get(path) else {
                for file in self.baseline().keys() {
                    if write.aliases(op, file)? {
                        return Ok(Some(
                            format!("Use the declared file {file} directly.")
                                .chars()
                                .take(300)
                                .collect(),
                        ));
                    }
                }
                continue;
            };
            if writes.len() != 1 {
                return Ok(Some(
                    "A declared file cannot be moved or replaced by another file.".into(),
                ));
            }
            ledger.readback(op.working_dir(), self.baseline())?;
            let current = ledger.current(path, original);
            ensure!(before == Some(current), "Stale write to {path}");
            let Some(next) = intended else {
                return Ok(Some("A declared file cannot be removed.".into()));
            };
            let tree = parse(original)?;
            let mut plan = Plan {
                original,
                edits: Substitutions::new(),
                scopes: Vec::new(),
            };
            for binding in self.task.bindings.iter().filter(|b| b.file == path) {
                let Some(scope) = add_rename(&mut plan.edits, original, binding, &tree) else {
                    return Ok(Some("Conflicting renames in the requested scope.".into()));
                };
                plan.scopes.push((scope, binding));
            }
            return Ok(plan
                .problem(current, next)
                .map(|text| text.chars().take(300).collect()));
        }
        Ok(None)
    }
}

struct Plan<'a> {
    original: &'a str,
    edits: Substitutions<'a>,
    scopes: Vec<(Range<usize>, &'a Binding)>,
}

#[derive(PartialEq)]
enum Extra<'a> {
    Insert(&'a str),
    Delete,
    Change(&'a str),
}

struct Difference<'a> {
    offset: usize,
    line: usize,
    extra: Extra<'a>,
}

#[derive(Default)]
struct Progress<'a> {
    renamed: BTreeSet<usize>,
    extras: Vec<Difference<'a>>,
}

impl Plan<'_> {
    fn problem(&self, current: &str, next: &str) -> Option<String> {
        let before = self.progress(current);
        let after = self.progress(next);
        // A command can leave extra changes. A repair can remove them in
        // stages, but cannot trade one for another or move one elsewhere.
        let mut prior = before.extras.iter();
        for change in &after.extras {
            if !prior.any(|old| old.offset == change.offset && old.extra == change.extra) {
                return Some(self.describe(change));
            }
        }
        if let Some(&at) = before.renamed.difference(&after.renamed).next() {
            let line = self.original[..at].bytes().filter(|b| *b == b'\n').count() + 1;
            return Some(format!("Line {line} would undo a requested rename."));
        }
        if !after.extras.is_empty() && before.extras.len() == after.extras.len() {
            return Some(self.describe(&after.extras[0]));
        }
        if current == next {
            return Some("This edit makes no change to the declared file.".into());
        }
        None
    }

    fn describe(&self, change: &Difference<'_>) -> String {
        let line = change.line;
        let scope = self.scopes.iter().find(|(span, _)| {
            span.contains(&change.offset)
                || (span.start >= change.offset
                    && !self.original[change.offset..span.start].contains('\n'))
        });
        if scope.is_none() && !matches!(change.extra, Extra::Insert(_)) {
            let kind = if matches!(self.scopes[0].1.scope, Scope::Function { .. }) {
                "function"
            } else {
                "range"
            };
            return format!("Line {line} is outside the requested {kind}.");
        }
        let binding = scope.unwrap_or(&self.scopes[0]).1;
        let reason = match change.extra {
            Extra::Insert(_) => format!("This edit adds a line at {line}."),
            Extra::Delete => format!("This edit removes line {line}."),
            Extra::Change(_) => format!("This edit changes other text at line {line}."),
        };
        format!(
            "{reason} Change only {} to {}.",
            binding.identifier, binding.replacement
        )
    }

    fn progress<'a>(&self, text: &'a str) -> Progress<'a> {
        let mut progress = Progress::default();
        if text == self.original {
            return progress;
        }
        let old: Vec<_> = self.original.split_inclusive('\n').collect();
        let new: Vec<_> = text.split_inclusive('\n').collect();
        let mut offset = 0;
        // A rename keeps line positions, even when its result is identical
        // to a neighbouring line. Align only when the line count changed.
        let ranges = if old.len() == new.len() {
            vec![(0..old.len(), 0..new.len())]
        } else {
            similar::capture_diff_slices(similar::Algorithm::Myers, &old, &new)
                .into_iter()
                .map(|op| (op.old_range(), op.new_range()))
                .collect()
        };
        for (indices, mut rows) in ranges {
            for index in indices {
                let end = offset + old[index].len();
                let line = rows.start + 1;
                let extra = match rows.next() {
                    None => Some(Extra::Delete),
                    Some(n) if old[index] == new[n] => None,
                    Some(n) if self.matches(offset..end, new[n], &mut progress.renamed) => None,
                    Some(n) => Some(Extra::Change(new[n])),
                };
                if let Some(extra) = extra {
                    progress.extras.push(Difference {
                        offset,
                        line,
                        extra,
                    });
                }
                offset = end;
            }
            for n in rows {
                progress.extras.push(Difference {
                    offset,
                    line: n + 1,
                    extra: Extra::Insert(new[n]),
                });
            }
        }
        progress
    }

    fn matches(&self, line: Range<usize>, mut text: &str, renamed: &mut BTreeSet<usize>) -> bool {
        let mut cursor = line.start;
        let mut changes = Vec::new();
        for (&start, &(end, new)) in self.edits.range(line.clone()) {
            let Some(rest) = text.strip_prefix(&self.original[cursor..start]) else {
                return false;
            };
            let old = &self.original[start..end];
            // Where one name prefixes the other, consume the longer match.
            if rest.starts_with(new) && (new.len() > old.len() || !rest.starts_with(old)) {
                changes.push(start);
                text = &rest[new.len()..];
            } else if let Some(rest) = rest.strip_prefix(old) {
                text = rest;
            } else {
                return false;
            }
            cursor = end;
        }
        if text != &self.original[cursor..line.end] {
            return false;
        }
        renamed.extend(changes);
        true
    }
}
