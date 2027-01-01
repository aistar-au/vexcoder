//! `edit_file`: finds the one place that a model means, in a file of which it saw only parts.
use anyhow::{Context, Result, bail};
use std::fs;

use super::super::pulse_ledger::{LocatedRead, SeparatedRename, read_before_editing};
use super::super::source::Version;
use super::ToolOperator;

const MAX_EDIT_SNIPPET_CHARS: usize = 2_000;
const MAX_EDIT_SNIPPET_LINES: usize = 80;
/// So near to a part that was read, a place still counts against the others.
const NEAR_LINES: usize = 3;
const MOST_LINES_NAMED: usize = 5;
/// Of a line that an error quotes.
const LINE_CHARS: usize = 120;

struct PreparedEdit {
    resolved: std::path::PathBuf,
    version: Version,
    edited: String,
    line: usize,
    _room: crate::tools::memory::Room,
}

impl ToolOperator {
    pub fn edit_file(&self, path: &str, old: &str, new: &str) -> Result<()> {
        self.edit_file_at(path, old, new).map(|_| ())
    }

    /// Returns the line where the change begins.
    pub(crate) fn edit_file_at(&self, path: &str, old_str: &str, new_str: &str) -> Result<usize> {
        let PreparedEdit {
            resolved,
            version,
            edited,
            line,
            _room,
        } = self.prepare_edit(path, old_str, new_str, |source| {
            self.approved_writes
                .as_deref()?
                .first()?
                .separated_edit(&self.workspace_key(path).ok()?, source)
        })?;
        if Version::of(&resolved, &self.memory, &|| Ok(()))? != version {
            bail!("{path} changed while it was edited. Nothing was written. Read it again.");
        }
        self.begin_write()?;
        fs::write(&resolved, edited).context("Failed to edit file")?;
        #[cfg(test)]
        crate::test_support::reads::observe_edit(&resolved);
        self.reads().invalidate(&resolved);
        Ok(line)
    }

    pub(crate) fn preview_edit(
        &self,
        path: &str,
        old: &str,
        new: &str,
        missing: impl FnOnce(&str) -> Option<SeparatedRename>,
    ) -> Result<String> {
        Ok(self.prepare_edit(path, old, new, missing)?.edited)
    }

    fn prepare_edit(
        &self,
        path: &str,
        old_str: &str,
        new_str: &str,
        missing: impl FnOnce(&str) -> Option<SeparatedRename>,
    ) -> Result<PreparedEdit> {
        self.require_known_write_result(path)?;
        let resolved = self.resolve_path(path)?;
        if resolved.is_dir() {
            bail!("edit_file expected a file path, got a directory: {path}");
        }
        let resolved = resolved
            .canonicalize()
            .context("Failed to read file for edit")?;
        self.ensure_path_is_within_workspace(&resolved)?;
        let (content, mut room) = self.whole_text(path, &resolved)?;

        if old_str.trim().is_empty() {
            bail!("edit_file requires a non-empty old_str");
        }
        if old_str.chars().count() > MAX_EDIT_SNIPPET_CHARS
            || new_str.chars().count() > MAX_EDIT_SNIPPET_CHARS
            || old_str.lines().count() > MAX_EDIT_SNIPPET_LINES
            || new_str.lines().count() > MAX_EDIT_SNIPPET_LINES
        {
            bail!(
                "edit_file requires focused snippets; old_str/new_str are too large (max {} chars or {} lines each)",
                MAX_EDIT_SNIPPET_CHARS,
                MAX_EDIT_SNIPPET_LINES
            );
        }

        let (old, new) = with_line_ends_of(&content, old_str, new_str);
        if old == new {
            bail!(
                "old_str and new_str are the same text, so {path} is as it was. Nothing was changed."
            );
        }
        if old == content {
            bail!(
                "edit_file refuses full-file replacement; provide a focused old_str snippet instead"
            );
        }

        let version = Version::of_bytes(content.as_bytes(), &self.memory);
        room.grow(places(&content, &old).count() * size_of::<usize>())?;
        let places: Vec<usize> = places(&content, &old).collect();
        let at = match places[..] {
            [] => {
                if let Some(rename) = missing(&content) {
                    let SeparatedRename::Ready { edited, line } = rename else {
                        bail!(read_before_editing(path));
                    };
                    return Ok(PreparedEdit {
                        resolved,
                        version,
                        edited,
                        line,
                        _room: room,
                    });
                }
                // Shared context can match even when the replacement is already present.
                if !new.trim().is_empty() {
                    let mut found = self::places(&content, &new);
                    if let (Some(at), None) = (found.next(), found.next()) {
                        let line = line_of(&content, at);
                        let limit = new.lines().count();
                        bail!(
                            "This change may already be in {path} at line {line}. Nothing changed. Check it with read_file offset={line}, limit={limit}. If it is there, go to the next change."
                        );
                    }
                }
                if let Some(line) = differing_line(&content, old_str) {
                    bail!(
                        "old_str was not found in {path}. {} Send a shorter edit with only the lines that change, copied exactly. Edit separate places one at a time.",
                        line.told("old_str")
                    );
                }
                bail!(
                    "old_str was not found in {path}. Find the place with search_files and read it before the edit."
                )
            }
            [at] => at,
            _ => match shown_once(
                &match self.edits_follow_reads {
                    true => self.reads().reads(&resolved, &version),
                    false => Vec::new(),
                },
                &content,
                &places,
                old.len(),
            ) {
                Some(at) => at,
                None => bail!(
                    "old_str appears {} times in {path} and must be unique. It is at {}. Add the lines around the one you mean.",
                    places.len(),
                    named(places.iter().map(|at| line_of(&content, *at)))
                ),
            },
        };
        let edited = [&content[..at], &new, &content[at + old.len()..]].concat();
        Ok(PreparedEdit {
            resolved,
            version,
            edited,
            line: line_of(&content, at),
            _room: room,
        })
    }
}

/// Many models leave `\r` out, although it is in what they read.
fn with_line_ends_of(content: &str, old: &str, new: &str) -> (String, String) {
    let ends = content.matches("\r\n").count();
    let all = ends == content.matches('\n').count();
    if ends == 0 || old.contains('\r') || (!all && content.contains(old)) {
        return (old.into(), new.into());
    }
    let new = new.replace("\r\n", "\n");
    (old.replace('\n', "\r\n"), new.replace('\n', "\r\n"))
}

/// Every place, also when two of them overlap.
fn places<'a>(content: &'a str, text: &'a str) -> impl Iterator<Item = usize> + 'a {
    let step = text.chars().next().map_or(1, char::len_utf8);
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = from + content[from..].find(text)?;
        from = at + step;
        Some(at)
    })
}

fn line_of(content: &str, at: usize) -> usize {
    content[..at].matches('\n').count() + 1
}

/// The one place in the parts of the file that were read since its last change. A place counts when
/// the model may have seen any line of it. It is only meant when one part that is in the prompt has
/// all its bytes.
fn shown_once(reads: &[LocatedRead], content: &str, places: &[usize], len: usize) -> Option<usize> {
    let seen = |first: usize, last: usize| {
        let near = |read: &LocatedRead| {
            read.lines.0 <= last + NEAR_LINES && first <= read.lines.1 + NEAR_LINES
        };
        reads.iter().any(near)
    };
    let (mut line, mut from, mut found) = (1, 0, None);
    for &at in places {
        line += content[from..at].matches('\n').count();
        from = at;
        let text = &content[at..at + len];
        let more = text.strip_suffix('\n').unwrap_or(text);
        let last = line + more.matches('\n').count();
        if seen(line, last) && found.replace(at).is_some() {
            return None;
        }
    }
    let at = found?;
    let bytes = at as u64..(at + len) as u64;
    let shown = |read: &LocatedRead| {
        let shown = read.shown.as_ref();
        shown.is_some_and(|shown| shown.start <= bytes.start && bytes.end <= shown.end)
    };
    reads.iter().any(shown).then_some(at)
}

pub(super) fn named(lines: impl Iterator<Item = usize>) -> String {
    let lines: Vec<usize> = lines.take(MOST_LINES_NAMED + 1).collect();
    let first = lines.iter().take(MOST_LINES_NAMED).map(usize::to_string);
    let first = first.collect::<Vec<_>>().join(", ");
    match lines.len() {
        1 => format!("line {first}"),
        n if n > MOST_LINES_NAMED => format!("lines {first} and more"),
        _ => format!("lines {first}"),
    }
}

/// Where a text leaves the file, although its first line is there. Both numbers count from 1.
pub(super) struct DifferingLine<'a> {
    first: usize,
    at: usize,
    in_file: Option<&'a str>,
    sent: &'a str,
}

impl DifferingLine<'_> {
    /// Names the line of the file and the one that `name` has in its place. A model that is only
    /// told where to look copies the same text again.
    pub(super) fn told(&self, name: &str) -> String {
        let short = |line: &str| line.trim().chars().take(LINE_CHARS).collect::<String>();
        let there = match self.in_file.map(short) {
            None => "after the end of the file".into(),
            Some(line) if line.is_empty() => "empty".into(),
            Some(line) => format!("`{line}`"),
        };
        let sent = match short(self.sent) {
            line if line.is_empty() => "an empty line".into(),
            line => format!("`{line}`"),
        };
        format!(
            "Its first line is at line {}. Line {} is {there}, but {name} has {sent} there.",
            self.first, self.at
        )
    }
}

fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// Of several places the one that agrees longest. `None` when the first line is not in the file, or
/// when only spaces differ.
pub(super) fn differing_line<'a>(content: &'a str, old: &'a str) -> Option<DifferingLine<'a>> {
    let sent: Vec<&str> = old.trim_matches(['\r', '\n']).lines().collect();
    let first = sent.first().filter(|line| !line.trim().is_empty())?;
    let lines: Vec<&str> = content.lines().collect();
    let places = (0..lines.len()).filter(|at| same_words(lines[*at], first));
    let agreed = |at: usize| {
        let both = sent.iter().zip(&lines[at..]);
        both.take_while(|(a, b)| same_words(a, b)).count()
    };
    let (count, at) = places
        .map(|at| (agreed(at), at))
        .max_by_key(|(count, at)| (*count, std::cmp::Reverse(*at)))?;
    Some(DifferingLine {
        first: at + 1,
        at: at + count + 1,
        in_file: lines.get(at + count).copied(),
        sent: sent.get(count)?,
    })
}
