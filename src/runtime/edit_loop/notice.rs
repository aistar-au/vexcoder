//! Model feedback from the same scoped identifiers used for the rename check.
use super::FileChecks;
use super::admission::{Binding, parse};
use super::native::{HIT_LIMIT, identifiers};
use crate::tools::pulse_ledger::PulseLedger;
use serde_json::Value;

struct Remaining<'a> {
    index: usize,
    lines: Vec<(usize, &'a str)>,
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
        ledger: &PulseLedger,
        input: &Value,
        prefix: &str,
    ) -> Option<String> {
        let path = input["path"].as_str()?;
        let old = input["old_str"].as_str().unwrap_or_default();
        let preferred = self.preferred(path, old);
        self.last_rename = None;
        let Remaining { index, lines } = self.remaining(ledger, Some(path), preferred)?;
        let notice = format_lines(prefix, &self.task.bindings[index], &lines);
        self.last_rename = Some(index);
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
                if lines.last().is_some_and(|&(line, _)| line == n) {
                    continue;
                }
                let before = source[..range.start]
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default();
                let start = range.start - before.len();
                let line = source[start..].lines().next().unwrap_or_default();
                lines.push((n, line));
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

fn format_lines(prefix: &str, b: &Binding, lines: &[(usize, &str)]) -> String {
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
    append_lines(text, lines, 300)
}

fn number_space(lines: &[(usize, &str)]) -> usize {
    lines.iter().map(|(n, _)| 1 + n.to_string().len()).sum()
}

fn append_lines(text: String, lines: &[(usize, &str)], budget: usize) -> String {
    // Reserve every line number, then fit complete source lines shortest first.
    let available = budget.saturating_sub(number_space(lines));
    let mut text: String = text.chars().take(available).collect();
    let mut room = available - text.chars().count();
    let mut order: Vec<_> = lines.iter().enumerate().collect();
    order.sort_by_key(|(_, (_, line))| line.chars().count());
    let mut show = vec![false; lines.len()];
    for (i, (_, line)) in order {
        let cost = 2 + line.chars().count();
        if cost > room {
            break;
        }
        show[i] = true;
        room -= cost;
    }
    for ((n, line), full) in lines.iter().zip(show) {
        text.push_str(&format!("\n{n}"));
        if full {
            text.push_str(": ");
            text.push_str(line);
        }
    }
    text
}
