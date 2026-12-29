//! Model feedback from the same scoped identifiers used for the rename check.
use super::FileChecks;
use super::admission::{Binding, Scope, parse};
use super::native::{HIT_LIMIT, identifiers};
use crate::tools::ToolOperator;
use crate::tools::pulse_ledger::{PulseLedger, read_before_editing};
use serde_json::Value;

struct Remaining<'a> {
    index: usize,
    lines: Vec<(usize, &'a str, usize)>,
}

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
        op: &ToolOperator,
        ledger: &mut PulseLedger,
        id: &str,
        input: &Value,
        output: Result<&str, String>,
    ) -> Option<String> {
        let prefix = match &output {
            Ok(text) => *text,
            // Keep the reason but omit the longer advice for ordinary edits.
            Err(reason) => reason.split_inclusive(". ").next()?.trim_end(),
        };
        self.rename_feedback(op, ledger, id, input, prefix, output.is_err())
    }

    pub(crate) fn rename_feedback(
        &mut self,
        op: &ToolOperator,
        ledger: &mut PulseLedger,
        id: &str,
        input: &Value,
        prefix: &str,
        refused: bool,
    ) -> Option<String> {
        let path = input["path"].as_str()?;
        let old = input["old_str"].as_str().unwrap_or_default();
        let preferred = self.preferred(path, old);
        self.last_rename = None;
        let bindings = &self.task.bindings;
        let edited = preferred.or_else(|| bindings.iter().position(|b| b.file == path))?;
        let Remaining { index, lines } =
            self.remaining(ledger, Some(path), preferred).or_else(|| {
                // A file can have more bindings after another file is declared.
                let mut seen = std::collections::BTreeSet::from([path]);
                bindings
                    .iter()
                    .filter(|b| seen.insert(b.file.as_str()))
                    .find_map(|b| self.remaining(ledger, Some(&b.file), None))
            })?;
        let binding = &bindings[index];
        let next_file = binding.file != path;
        if next_file && self.task.native_failure_for(ledger, Some(path)).is_some() {
            // A missing scope or an unexpected change is not a finished rename.
            return None;
        }
        let prefix = if next_file && !refused {
            prefix.split_inclusive(". ").next()?.trim_end()
        } else {
            prefix
        };
        let needs_read = next_file && !ledger.has_current_read(op, &binding.file);
        let render = |rows: &[(usize, &str, usize)]| {
            if next_file {
                format_next(
                    prefix,
                    refused.then_some(&bindings[edited]),
                    binding,
                    rows,
                    needs_read,
                )
            } else {
                Some(format_lines(prefix, binding, rows))
            }
        };
        let notice = render(&lines)?;
        let cut = if refused {
            // The full result stays in the record. Repeated refusals show
            // just the first remaining line, with the reason on every cut.
            Some(if ledger.seen_refusals.contains(&index) {
                render(&lines[..1])?
            } else {
                notice.clone()
            })
        } else {
            None
        };
        self.last_rename = Some(index);
        if let Some(cut) = cut {
            ledger.seen_refusals.insert(index);
            ledger.refused_renames.insert(id.into(), cut);
        } else if next_file {
            ledger.next_file_receipt = Some((id.to_owned(), prefix.to_owned()));
        } else if preferred.is_none_or(|wanted| wanted == index) {
            ledger.seen_refusals.remove(&index);
            ledger.partial_edits.insert(id.to_owned());
        }
        Some(notice)
    }

    pub(super) fn retry(&self, ledger: &PulseLedger, prefix: &str) -> Option<String> {
        let Remaining { index, lines } = self.remaining(ledger, None, self.last_rename)?;
        Some(format_lines(prefix, &self.task.bindings[index], &lines))
    }

    fn remaining<'a>(
        &'a self,
        ledger: &'a PulseLedger,
        path: Option<&str>,
        preferred: Option<usize>,
    ) -> Option<Remaining<'a>> {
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
                return Some(Remaining { index, lines });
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
    for pair in lines.windows(2) {
        let (first, second) = (pair[0].0, pair[1].0);
        if second > first + 1 {
            text.push_str(&format!("Lines {first} and {second} are apart.\n"));
        }
    }
    text.push_str(&format!(
        "Rename `{}` to `{}` in these lines, one line per edit:",
        b.identifier, b.replacement
    ));
    append_lines(text, b, lines, 300)
}

fn format_next(
    prefix: &str,
    finished: Option<&Binding>,
    b: &Binding,
    lines: &[(usize, &str, usize)],
    needs_read: bool,
) -> Option<String> {
    let mut text = format!("{prefix}\n");
    if let Some(done) = finished {
        let scope = match &done.scope {
            Scope::Function { function } => function.clone(),
            Scope::Range { first, last, .. } => format!("lines {first}–{last}"),
        };
        text.push_str(&format!(
            "The rename of {} in {scope} is finished.\n",
            done.identifier
        ));
    }
    let read = if needs_read {
        format!("\n{}", read_before_editing(&b.file))
    } else {
        String::new()
    };
    let heading = format!(
        "Next, in {}: rename {} to {}",
        b.file, b.identifier, b.replacement
    );
    let guidance = " in these lines, one line per edit";
    let minimum: usize = lines
        .iter()
        .map(|(n, _, _)| format!("\n{n}: ").len() + 1)
        .sum();
    let fits = |s: &str| s.chars().count() + minimum <= 300;
    let intro = text.len();
    text.push_str(&heading);
    if fits(&format!("{text}{guidance}:{read}")) {
        text.push_str(guidance);
    }
    text.push(':');
    if !fits(&format!("{text}{read}")) {
        // Use the path once. Never cut a path or a rename operand in half.
        let location = if needs_read {
            read.trim().to_owned()
        } else {
            format!("Next, in {}:", b.file)
        };
        text.truncate(intro);
        let action = format!("{location}\nRename {} to {}:", b.identifier, b.replacement);
        if !fits(&format!("{text}{action}")) {
            text = format!("{prefix}\n");
        }
        text.push_str(&action);
        return fits(&text).then(|| append_lines(text, b, lines, 300));
    }
    let mut notice = append_lines(text, b, lines, 300 - read.chars().count());
    notice.push_str(&read);
    Some(notice)
}

fn append_lines(
    mut text: String,
    b: &Binding,
    lines: &[(usize, &str, usize)],
    budget: usize,
) -> String {
    let mut room = budget.saturating_sub(text.chars().count());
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
    text.chars().take(budget).collect()
}
