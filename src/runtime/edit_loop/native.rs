use super::admission::{Admission, Binding, parse};
use crate::skills::CheckKind;
use crate::tools::pulse_ledger::PulseLedger;
use std::collections::BTreeMap;
use std::ops::Range;

pub(super) const HIT_LIMIT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Reason {
    Scope,
    Remaining,
    Unexpected,
}

pub(super) struct Failure {
    pub reason: Reason,
    pub binding: usize,
    pub lines: Vec<usize>,
}

impl Failure {
    pub fn notice(&self, task: &Admission) -> String {
        let binding = &task.bindings[self.binding];
        let path = &binding.file;
        let locations = self
            .lines
            .iter()
            .map(|n| format!("{path}:{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        match self.reason {
            Reason::Scope => {
                format!("Unresolved scope in {path}. Read the current file before editing.")
            }
            Reason::Remaining => {
                format!(
                    "Rename `{}` to `{}` at {locations}. Read the current function before editing.",
                    binding.identifier, binding.replacement
                )
            }
            Reason::Unexpected => format!(
                "Change outside the requested rename at {locations}. Read the current lines before editing."
            ),
        }
    }
}

impl Admission {
    pub(super) fn native_failure(&self, ledger: &PulseLedger) -> Option<Failure> {
        self.native_failure_for(ledger, None)
    }

    pub(super) fn native_failure_for(
        &self,
        ledger: &PulseLedger,
        only: Option<&str>,
    ) -> Option<Failure> {
        let checks = &self.skill.as_ref()?.checks;
        let has = |kind| checks.iter().any(|c| c.kind == kind);
        if checks.is_empty() {
            return None;
        }
        for (file, original) in &self.original {
            if only.is_some_and(|path| file != path) {
                continue;
            }
            let current = ledger.current(file, original);
            let bindings = self
                .bindings
                .iter()
                .enumerate()
                .filter(|(_, b)| b.file == *file);
            let mut edits = BTreeMap::new();
            let mut hits = BTreeMap::new();
            let mut first = None;
            let old_tree = parse(original);
            let new_tree = parse(current);
            for (index, b) in bindings {
                first.get_or_insert(index);
                let unresolved = || Failure {
                    reason: Reason::Scope,
                    binding: index,
                    lines: vec![],
                };
                let (Ok(old), Ok(new)) = (&old_tree, &new_tree) else {
                    return Some(unresolved());
                };
                let Ok(now) = b.scope.resolve(current, false, new) else {
                    return Some(unresolved());
                };
                if has(CheckKind::AbsentIdentifier) {
                    for token in identifiers(current, b, now, new).take(HIT_LIMIT) {
                        hits.entry(token.1).or_insert(index);
                    }
                }
                if has(CheckKind::RenameOnly) && add_rename(&mut edits, original, b, old).is_none()
                {
                    return Some(unresolved());
                }
            }
            if let Some((_, &binding)) = hits.first_key_value() {
                return Some(Failure {
                    reason: Reason::Remaining,
                    binding,
                    lines: hits
                        .into_iter()
                        .filter_map(|(line, index)| (index == binding).then_some(line))
                        .take(HIT_LIMIT)
                        .collect(),
                });
            }
            if has(CheckKind::RenameOnly) {
                // Apply all substitutions to admission offsets in one pass.
                let mut expected = String::with_capacity(original.len());
                let mut cursor = 0;
                for (start, (end, replacement)) in edits {
                    expected.push_str(&original[cursor..start]);
                    expected.push_str(replacement);
                    cursor = end;
                }
                expected.push_str(&original[cursor..]);
                let mut before = expected.split_inclusive('\n');
                let mut after = current.split_inclusive('\n');
                let mut lines = Vec::new();
                for line in 1.. {
                    match (before.next(), after.next()) {
                        (None, None) => break,
                        (a, b) if a != b => {
                            lines.push(line);
                            if lines.len() == HIT_LIMIT {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if !lines.is_empty() {
                    return Some(Failure {
                        reason: Reason::Unexpected,
                        binding: first?,
                        lines,
                    });
                }
            }
        }
        None
    }
}

pub(super) type Substitutions<'a> = BTreeMap<usize, (usize, &'a str)>;

pub(super) fn add_rename<'a>(
    edits: &mut Substitutions<'a>,
    original: &str,
    binding: &'a Binding,
    tree: &tree_sitter::Tree,
) -> Option<Range<usize>> {
    let scope = binding.scope.resolve(original, true, tree).ok()?;
    for (range, _) in identifiers(original, binding, scope.clone(), tree) {
        let edit = (range.end, binding.replacement.as_str());
        if edits
            .insert(range.start, edit)
            .is_some_and(|prior| prior != edit)
        {
            return None;
        }
    }
    Some(scope)
}

pub(super) fn identifiers(
    source: &str,
    binding: &Binding,
    scope: Range<usize>,
    tree: &tree_sitter::Tree,
) -> impl Iterator<Item = (Range<usize>, usize)> {
    let mut done = false;

    let mut cursor = tree.walk();
    std::iter::from_fn(move || {
        while !done {
            let node = cursor.node();
            let hit = if scope.contains(&node.start_byte())
                && matches!(
                    node.kind(),
                    "identifier"
                        | "type_identifier"
                        | "field_identifier"
                        | "shorthand_field_identifier"
                )
                && source[node.byte_range()].trim_start_matches("r#") == binding.identifier
            {
                Some((
                    node.end_byte() - binding.identifier.len()..node.end_byte(),
                    node.start_position().row + 1,
                ))
            } else {
                None
            };
            if !(node.end_byte() > scope.start
                && node.start_byte() < scope.end
                && cursor.goto_first_child())
            {
                while !cursor.goto_next_sibling() {
                    if !cursor.goto_parent() {
                        done = true;
                        break;
                    }
                }
            }
            if hit.is_some() {
                return hit;
            }
        }
        None
    })
}
