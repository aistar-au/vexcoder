//! `apply_patch`: a unified diff for one file. A model copies the lines well and counts them badly,
//! so the text of a hunk finds its place and the numbers in `@@` are not used.
use anyhow::{Result, bail};
use std::borrow::Cow;

use super::edit::{differing_line, named, nearest};

/// The lines of one `@@` part, without their first character.
#[derive(Default)]
struct Hunk {
    lines: Vec<(Kind, String)>,
    /// The last line of the new text has no line end.
    open_end: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Same,
    Out,
    In,
}

pub(super) struct Patched {
    pub text: String,
    /// The line of the new text where each hunk begins to change it.
    pub at: Vec<usize>,
    pub removed: usize,
    pub added: usize,
}

/// `content` is `None` for a file that is not there. All hunks fit, or nothing comes back.
pub(super) fn patched(path: &str, content: Option<&str>, patch: &str) -> Result<Patched> {
    let hunks = read(path, patch)?;
    let old: Vec<&str> = content.unwrap_or("").split_inclusive('\n').collect();
    let bare: Vec<&str> = old.iter().map(|line| without_end(line)).collect();
    let crlf =
        !old.is_empty() && old.iter().filter(|line| line.ends_with("\r\n")).count() * 2 > old.len();
    let end = if crlf { "\r\n" } else { "\n" };
    let had_end = old.last().is_none_or(|line| line.ends_with('\n'));

    let mut new: Vec<Cow<'_, str>> = Vec::with_capacity(old.len());
    let mut done = Patched {
        text: String::new(),
        at: Vec::new(),
        removed: 0,
        added: 0,
    };
    let (mut next, mut open_end) = (0, !had_end);
    for (index, hunk) in hunks.iter().enumerate() {
        let number = index + 1;
        let wanted: Vec<&str> = hunk
            .lines
            .iter()
            .filter(|(kind, _)| *kind != Kind::In)
            .map(|(_, line)| line.as_str())
            .collect();
        let at = match (wanted.is_empty(), bare.is_empty()) {
            (true, true) => 0,
            (true, false) => bail!(
                "Hunk {number} has only new lines, so its place in {path} is not known. Add the lines around it. Nothing was changed."
            ),
            (false, _) => {
                if content.is_none() {
                    bail!(
                        "{path} does not exist, and hunk {number} needs lines of it. Nothing was changed."
                    );
                }
                let places: Vec<usize> = (0..=bare.len().saturating_sub(wanted.len()))
                    .filter(|at| bare[*at..].starts_with(&wanted))
                    .collect();
                match places[..] {
                    [at] if at >= next => at,
                    [_] => bail!(
                        "Hunk {number} comes before the end of hunk {index} in {path}. Send the hunks in the order of the file. Nothing was changed."
                    ),
                    [] => {
                        let (content, wanted) = (content.unwrap_or(""), wanted.join("\n"));
                        let told = match differing_line(content, &wanted) {
                            Some(line) => format!(" {}", line.told("the hunk")),
                            None => nearest(content, &wanted),
                        };
                        bail!(
                            "Hunk {number} does not fit {path}: its old lines are not there one after the other.{told} Nothing was changed."
                        )
                    }
                    _ => bail!(
                        "The old lines of hunk {number} are in {path} {} times, at {}. Add more of the lines around the change. Nothing was changed.",
                        places.len(),
                        named(places.iter().map(|at| at + 1))
                    ),
                }
            }
        };
        new.extend(old[next..at].iter().map(|line| Cow::from(*line)));
        next = at;
        let mut first = None;
        for (kind, line) in &hunk.lines {
            match kind {
                // The line of the file, with the end that it has there.
                Kind::Same => new.push(old[next].into()),
                Kind::In => new.push(format!("{line}{end}").into()),
                Kind::Out => {}
            }
            if *kind != Kind::Same {
                first.get_or_insert(new.len() + usize::from(*kind == Kind::Out));
            }
            next += usize::from(*kind != Kind::In);
            done.added += usize::from(*kind == Kind::In);
            done.removed += usize::from(*kind == Kind::Out);
        }
        done.at.extend(first);
        if next == old.len() {
            open_end = hunk.open_end
                || (open_end
                    && hunk
                        .lines
                        .last()
                        .is_some_and(|(kind, _)| *kind == Kind::Same));
        }
    }
    new.extend(old[next..].iter().map(|line| Cow::from(*line)));
    done.text
        .reserve_exact(new.iter().map(|line| line.len() + 2).sum());

    let last = new.len().saturating_sub(1);
    for (index, line) in new.iter().enumerate() {
        done.text.push_str(without_end(line));
        if index < last || !open_end {
            done.text.push_str(match line.ends_with('\n') {
                true => &line[without_end(line).len()..],
                false => end,
            });
        }
    }
    if content == Some(done.text.as_str()) {
        bail!("The patch changes nothing: its new lines are the old ones. {path} is as it was.");
    }
    Ok(done)
}

/// What is wrong with the text of a patch whatever the file says, so nobody is asked to allow it.
pub(crate) fn check_patch(path: &str, patch: &str) -> Result<()> {
    read(path, patch).map(drop)
}

fn without_end(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

fn read(path: &str, patch: &str) -> Result<Vec<Hunk>> {
    let lines: Vec<&str> = patch.lines().collect();
    let header = |at: usize| {
        lines[at].starts_with("diff --git ")
            || (lines[at].starts_with("--- ")
                && lines
                    .get(at + 1)
                    .is_some_and(|line| line.starts_with("+++ ")))
    };
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if header(at) && !hunks.is_empty() {
            bail!(
                "The patch is for more than one file. Send one apply_patch for each file. Nothing was changed."
            );
        }
        if line.starts_with("@@") {
            hunks.push(Hunk::default());
        } else if let Some(hunk) = hunks.last_mut() {
            match line.split_at_checked(1) {
                None if line.is_empty() => hunk.lines.push((Kind::Same, String::new())),
                Some((" ", rest)) => hunk.lines.push((Kind::Same, rest.into())),
                Some(("-", rest)) => hunk.lines.push((Kind::Out, rest.into())),
                Some(("+", rest)) => hunk.lines.push((Kind::In, rest.into())),
                Some(("\\", _)) => {
                    hunk.open_end = hunk
                        .lines
                        .last()
                        .is_some_and(|(kind, _)| *kind != Kind::Out)
                }
                _ => bail!(
                    "Line {} of the patch begins with neither a space, \"-\" nor \"+\": {line:?}. Nothing was changed.",
                    at + 1
                ),
            }
        } else if let Some(name) = line.strip_prefix("+++ ") {
            let name = name.split('\t').next().unwrap_or(name).trim();
            let named = name.strip_prefix("b/").unwrap_or(name);
            if named == "/dev/null" {
                bail!("apply_patch does not delete files. Nothing was changed.");
            }
            let path = path.trim().trim_start_matches("./");
            if named != path && name != path {
                bail!("\"path\" is {path}, but the patch is for {named}. Nothing was changed.");
            }
        }
        at += 1;
    }
    if hunks.is_empty() {
        bail!(
            "The patch has no line that begins with @@. Send a unified diff, as git diff prints it. For a whole file there is write_file. Nothing was changed."
        );
    }
    for hunk in &mut hunks {
        // Empty lines after the last one that says something are the end of the text.
        while hunk.lines.len() > 1
            && hunk
                .lines
                .last()
                .is_some_and(|(kind, line)| *kind == Kind::Same && line.is_empty())
        {
            hunk.lines.pop();
        }
    }
    if hunks
        .iter()
        .all(|hunk| hunk.lines.iter().all(|(kind, _)| *kind == Kind::Same))
    {
        bail!("The patch has no line with \"-\" or \"+\", so it changes nothing.");
    }
    let without = |hunk: &Hunk, not: Kind| -> Vec<String> {
        let lines = hunk.lines.iter().filter(|(kind, _)| *kind != not);
        lines.map(|(_, line)| line.clone()).collect()
    };
    // A line with "\\" may say that only the end of the file is new.
    if !lines.iter().any(|line| line.starts_with('\\'))
        && hunks
            .iter()
            .all(|hunk| without(hunk, Kind::In) == without(hunk, Kind::Out))
    {
        bail!(
            "The patch changes nothing: its \"+\" lines are the same as its \"-\" lines. Write the old line with \"-\" and the new one with \"+\"."
        );
    }
    Ok(hunks)
}
