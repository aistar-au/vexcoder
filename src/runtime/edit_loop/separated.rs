//! The model can omit unchanged lines between complete, unique lines of one rename.
use super::FileChecks;
use super::admission::parse;
use super::native::identifiers;
use crate::tools::{
    ToolOperator,
    pulse_ledger::{PulseLedger, SeparatedRename},
    source::Version,
};
use serde_json::Value;

impl FileChecks {
    pub(crate) fn separated_rename(
        &self,
        op: &ToolOperator,
        ledger: &PulseLedger,
        input: &Value,
        source: &str,
    ) -> Option<SeparatedRename> {
        let file_key = op.workspace_key(input["path"].as_str()?).ok()?;
        let path = file_key.as_str();
        let original = self.task.original.get(path)?;
        if source != ledger.current(path, original) {
            return None;
        }
        let old = input["old_str"].as_str()?;
        let new = input["new_str"].as_str()?;
        if old.lines().count() < 2
            || old.lines().count() != new.lines().count()
            || old.ends_with('\n') != new.ends_with('\n')
        {
            return None;
        }
        let file = op.existing_path(path).ok()??.canonicalize().ok()?;
        let version = Version::of_bytes(source.as_bytes(), op.memory());
        let mut wanted: std::collections::BTreeMap<_, _> =
            old.lines().map(|text| (text, None)).collect();
        let mut start = 0;
        for (row, raw) in source.split_inclusive('\n').enumerate() {
            let text = raw.lines().next()?;
            if let Some(hit) = wanted.get_mut(text)
                && hit.replace((row, start..start + text.len())).is_some()
            {
                return None;
            }
            start += raw.len();
        }
        let mut lines = Vec::new();
        for (before, after) in old.lines().zip(new.lines()) {
            let (row, range) = wanted.remove(before)??;
            if lines.last().is_some_and(|&(n, _, _)| n >= row) {
                return None;
            }
            lines.push((row, range, after));
        }
        let tree = parse(source).ok()?;
        for binding in self.task.bindings.iter().filter(|b| b.file == path) {
            let Ok(scope) = binding.scope.resolve(source, false, &tree) else {
                continue;
            };
            let mut edits = Vec::new();
            for (span, n) in identifiers(source, binding, scope, &tree) {
                if let Ok(index) = lines.binary_search_by_key(&(n - 1), |line| line.0)
                    && source[lines[index].1.clone()] != *lines[index].2
                {
                    edits.push((span, index));
                }
            }
            let Some((_, first)) = edits.first() else {
                continue;
            };
            let mut expected: Vec<_> = lines
                .iter()
                .map(|(_, span, _)| source[span.clone()].to_owned())
                .collect();
            for (span, index) in edits.iter().rev() {
                let start = lines[*index].1.start;
                expected[*index]
                    .replace_range(span.start - start..span.end - start, &binding.replacement);
            }
            if expected.iter().zip(&lines).all(|(a, (_, _, b))| a == b) {
                let reads = op.reads();
                if lines.iter().any(|(_, range, _)| {
                    reads
                        .covering(&file, &version, &(range.start as u64..range.end as u64))
                        .is_none()
                }) {
                    return Some(SeparatedRename::NeedsRead);
                }
                drop(reads);
                let mut edited = source.to_owned();
                for (span, _) in edits.iter().rev() {
                    edited.replace_range(span.clone(), &binding.replacement);
                }
                return Some(SeparatedRename::Ready {
                    edited,
                    line: lines[*first].0 + 1,
                });
            }
        }
        None
    }
}
