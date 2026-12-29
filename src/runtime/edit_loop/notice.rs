//! Model feedback from the same scoped identifiers used for the rename check.
use super::FileChecks;
use super::admission::{Binding, parse};
use super::native::{HIT_LIMIT, identifiers};
use crate::tools::pulse_ledger::PulseLedger;
use serde_json::Value;

impl FileChecks {
    fn preferred(&self, path: &str, old: &str) -> Option<usize> {
        self.task.bindings.iter().position(|b| {
            b.file == path
                && old
                    .split(|c: char| c != '_' && !c.is_alphanumeric())
                    .any(|word| word == b.identifier)
        })
    }

    pub(crate) fn cut_rename(&mut self, fields: Option<&(String, String)>) {
        self.last_rename = fields.and_then(|(path, old)| {
            self.preferred(path, old)
                .or_else(|| self.task.bindings.iter().position(|b| b.file == *path))
        });
    }

    pub(crate) fn edit_feedback(
        &mut self,
        ledger: &mut PulseLedger,
        id: &str,
        input: &Value,
        output: Option<&str>,
    ) -> Option<String> {
        let path = input["path"].as_str()?;
        let old = input["old_str"].as_str().unwrap_or_default();
        let preferred = self.preferred(path, old);
        let refused;
        let prefix = match output {
            Some(text) => text,
            None => {
                refused = format!("Nothing changed in {path}.");
                &refused
            }
        };
        self.last_rename = None;
        let (index, notice) = self.remaining(ledger, Some(path), preferred, prefix)?;
        self.last_rename = Some(index);
        if output.is_none() {
            if let Some(list) = notice
                .strip_prefix(prefix)
                .and_then(|s| s.strip_prefix('\n'))
                && list.lines().nth(1).is_some()
            {
                let count = if ledger.seen_refusals.insert(index) {
                    HIT_LIMIT
                } else {
                    1
                };
                ledger.refused_renames.insert(
                    id.into(),
                    list.lines().take(count + 1).collect::<Vec<_>>().join("\n"),
                );
            }
        } else if preferred.is_none_or(|wanted| wanted == index) {
            ledger.seen_refusals.remove(&index);
            ledger.partial_edits.insert(id.to_owned());
        }
        Some(notice)
    }

    pub(super) fn retry(&self, ledger: &PulseLedger, prefix: &str) -> Option<String> {
        self.remaining(ledger, None, self.last_rename, prefix)
            .map(|(_, text)| text)
    }

    fn remaining(
        &self,
        ledger: &PulseLedger,
        path: Option<&str>,
        preferred: Option<usize>,
        prefix: &str,
    ) -> Option<(usize, String)> {
        let bindings = &self.task.bindings;
        let order = preferred
            .into_iter()
            .chain((0..bindings.len()).filter(|i| Some(*i) != preferred));
        for index in order {
            let b = &bindings[index];
            if path.is_some_and(|file| file != b.file) {
                continue;
            }
            let source = ledger.current(&b.file, &self.task.original[&b.file]);
            let Ok(tree) = parse(source) else { continue };
            let Ok(scope) = b.scope.resolve(source, false, &tree) else {
                continue;
            };
            let mut lines = Vec::new();
            for (range, n) in identifiers(source, b, scope, &tree) {
                if lines.last().is_some_and(|&(line, _, _)| line == n) {
                    continue;
                }
                let before = source[..range.start]
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default();
                let start = range.start - before.len();
                let line = source[start..].lines().next().unwrap_or_default();
                lines.push((n, line, before.chars().count()));
                if lines.len() == HIT_LIMIT {
                    break;
                }
            }
            if !lines.is_empty() {
                return Some((index, format_lines(prefix, b, &lines)));
            }
        }
        None
    }
}

fn format_lines(prefix: &str, b: &Binding, lines: &[(usize, &str, usize)]) -> String {
    let mut text = String::new();
    if !prefix.is_empty() {
        text.push_str(prefix);
        text.push('\n');
    }
    text.push_str(&format!(
        "Rename `{}` to `{}` in these lines, one line per edit:",
        b.identifier, b.replacement
    ));
    let mut room = 300usize.saturating_sub(text.chars().count());
    for (n, _, _) in lines {
        room = room.saturating_sub(format!("\n{n}: ").len());
    }
    // Allocate short lines first so a longer line stays exact whenever it fits.
    let mut lengths: Vec<_> = lines
        .iter()
        .map(|(_, line, _)| line.chars().count())
        .collect();
    lengths.sort_unstable();
    let mut limit = 0;
    for (i, count) in lengths.into_iter().enumerate() {
        limit = room / (lines.len() - i);
        if count >= limit {
            break;
        }
        room -= count;
    }
    for &(n, line, at) in lines {
        let count = line.chars().count();
        let shown = if count <= limit {
            line.to_owned()
        } else if limit < 3 {
            "…".into()
        } else {
            let width = limit - 2;
            let start = (at + b.identifier.chars().count() / 2)
                .saturating_sub(width / 2)
                .min(count - width);
            let part: String = line.chars().skip(start).take(width).collect();
            let left = if start > 0 { "…" } else { "" };
            let right = if start + width < count { "…" } else { "" };
            format!("{left}{part}{right}")
        };
        text.push_str(&format!("\n{n}: {shown}"));
    }
    text.chars().take(300).collect()
}
