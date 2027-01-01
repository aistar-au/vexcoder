//! `apply_patch`: a unified diff for one file. A model copies the lines well and counts them badly,
//! so the text of a hunk finds its place and the numbers in `@@` are not used.
use anyhow::{Result, bail};
use std::borrow::Cow;

use super::edit::{differing_line, named};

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

/// `content` is `None` for a file that is not there. All hunks fit, or nothing comes back.
pub(super) fn patched(path: &str, content: Option<&str>, patch: &str) -> Result<String> {
    let hunks = read(path, patch)?;
    let old: Vec<&str> = content.unwrap_or("").split_inclusive('\n').collect();
    let bare: Vec<&str> = old.iter().map(|line| without_end(line)).collect();
    let crlf =
        !old.is_empty() && old.iter().filter(|line| line.ends_with("\r\n")).count() * 2 > old.len();
    let end = if crlf { "\r\n" } else { "\n" };
    let had_end = old.last().is_none_or(|line| line.ends_with('\n'));

    let mut new: Vec<Cow<'_, str>> = Vec::with_capacity(old.len());
    let mut previous_start = 0;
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
                    [at] if at + wanted.len() > previous_start => {
                        let line = at.max(previous_start) + 1;
                        bail!(
                            "Hunks {index} and {number} overlap in {path} at line {line}. Combine the changes into one hunk and include shared context only once. Nothing was changed."
                        );
                    }
                    [_] => bail!(
                        "Hunk {number} comes before the end of hunk {index} in {path}. Send the hunks in the order of the file. Nothing was changed."
                    ),
                    [] => {
                        if let Some((line, count)) = applied_at(&bare, hunk) {
                            let which = match hunks.len() {
                                1 => "This change".to_owned(),
                                _ => format!("Hunk {number}"),
                            };
                            let next = match hunks.len() {
                                1 => "go to the next change",
                                _ => "leave that hunk out",
                            };
                            bail!(
                                "{which} may already be in {path} at line {line}. Nothing changed. Check it with read_file offset={line}, limit={count}. If it is there, {next}."
                            );
                        }
                        let (content, wanted) = (content.unwrap_or(""), wanted.join("\n"));
                        let told = differing_line(content, &wanted)
                            .map(|line| format!(" {}", line.told("the hunk")))
                            .unwrap_or_default();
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
        previous_start = at;
        next = at;
        for (kind, line) in &hunk.lines {
            match kind {
                // The line of the file, with the end that it has there.
                Kind::Same => new.push(old[next].into()),
                Kind::In => new.push(format!("{line}{end}").into()),
                Kind::Out => {}
            }
            next += usize::from(*kind != Kind::In);
        }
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
    let mut text = String::with_capacity(new.iter().map(|line| line.len() + 2).sum());
    let last = new.len().saturating_sub(1);
    for (index, line) in new.iter().enumerate() {
        text.push_str(without_end(line));
        if index < last || !open_end {
            text.push_str(match line.ends_with('\n') {
                true => &line[without_end(line).len()..],
                false => end,
            });
        }
    }
    if content == Some(text.as_str()) {
        bail!("The patch changes nothing: its new lines are the old ones. {path} is as it was.");
    }
    Ok(text)
}

/// The line and length of a hunk's new side, when the hunk adds lines and the
/// file holds that side in exactly one place.
fn applied_at(bare: &[&str], hunk: &Hunk) -> Option<(usize, usize)> {
    if !hunk.lines.iter().any(|(kind, _)| *kind == Kind::In) {
        return None;
    }
    let new: Vec<&str> = hunk
        .lines
        .iter()
        .filter(|(kind, _)| *kind != Kind::Out)
        .map(|(_, line)| line.as_str())
        .collect();
    let mut places = (0..bare.len()).filter(|at| bare[*at..].starts_with(&new));
    match (places.next(), places.next()) {
        (Some(at), None) => Some((at + 1, new.len())),
        _ => None,
    }
}

/// What is wrong with the text of a patch whatever the file says, so nobody is asked to allow it.
pub(crate) fn check_patch(path: &str, patch: &str) -> Result<()> {
    read(path, patch).map(drop)
}

fn without_end(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

fn parse(path: &str, patch: &str) -> Result<Vec<Hunk>> {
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
    Ok(hunks)
}

fn read(path: &str, patch: &str) -> Result<Vec<Hunk>> {
    let hunks = parse(path, patch)?;
    check_change(&hunks, patch)?;
    Ok(hunks)
}

fn check_change(hunks: &[Hunk], patch: &str) -> Result<()> {
    const FORM: &str = "Send just the changed lines. Use the exact indentation after each marker. Example of a replacement:\n@@\n-    old();\n+    new();\nOr call edit_file with old_str set to the lines to replace and new_str set to their replacement.";
    if hunks
        .iter()
        .all(|hunk| hunk.lines.iter().all(|(kind, _)| *kind == Kind::Same))
    {
        bail!("The patch has no line with \"-\" or \"+\", so it changes nothing. {FORM}");
    }
    // A line with "\\" may say that only the end of the file is new.
    if !patch.lines().any(|line| line.starts_with('\\'))
        && hunks.iter().all(|hunk| {
            let without = |skip| {
                hunk.lines
                    .iter()
                    .filter(move |(kind, _)| *kind != skip)
                    .map(|(_, line)| line)
            };
            without(Kind::In).eq(without(Kind::Out))
        })
    {
        bail!("The patch changes nothing: its \"+\" lines are the same as its \"-\" lines. {FORM}");
    }
    Ok(())
}

/// A model may copy indented source verbatim without adding the context
/// prefix. Check the original bytes before interpreting that space as syntax.
fn copied_source(patch: &str, visible: &str) -> bool {
    let body: Vec<_> = patch
        .lines()
        .skip_while(|line| !line.starts_with("@@"))
        .skip(1)
        .collect();
    body.len() >= 3
        && body.iter().all(|line| line.starts_with(' '))
        && visible
            .lines()
            .take(512)
            .collect::<Vec<_>>()
            .windows(body.len())
            .any(|part| part == body)
}

/// Recover missing addition markers only for a single declared insertion.
/// Header positions never select the target. Every context line must match,
/// and the normal patch operator still requires one match in the whole file.
pub(crate) fn marked_insertion(path: &str, patch: &str, visible: &str) -> Option<String> {
    if patch.len() > 8192 {
        return None;
    }
    let (header, body) = patch.split_once('\n')?;
    let (minus, plus) = header
        .strip_prefix("@@ -")?
        .strip_suffix(" @@")?
        .split_once(" +")?;
    let count = |part: &str| {
        let (offset, len) = part.split_once(',')?;
        offset.parse::<usize>().ok()?;
        len.parse::<usize>().ok()
    };
    let added = count(plus)?.checked_sub(count(minus)?)?;
    if !(1..=3).contains(&added)
        || copied_source(patch, visible)
        || !body.lines().all(|s| s.starts_with(' '))
    {
        return None;
    }
    let hunks = parse(path, patch).ok()?;
    let [hunk] = hunks.as_slice() else {
        return None;
    };
    let lines: Vec<_> = hunk.lines.iter().map(|(_, text)| text.as_str()).collect();
    let old: Vec<_> = visible.lines().take(512).collect();
    if lines.len() < added + 4 || old.windows(lines.len()).any(|part| part == lines) {
        return None;
    }
    let mut place = None;
    for part in old.windows(lines.len() - added) {
        let i = part.iter().zip(&lines).take_while(|(a, b)| a == b).count();
        if part[i..] != lines[i + added..] {
            continue;
        }
        // A repeated adjacent line makes more than one placement possible.
        if (i > 0 && part[i - 1] == lines[i + added - 1]) || place.replace(i).is_some() {
            return None;
        }
    }
    let at = place?;
    if at < 2
        || at + added + 2 > lines.len()
        || lines[at - 1].trim().is_empty()
        || lines[at + added].trim().is_empty()
        || lines[at..at + added].iter().all(|s| s.trim().is_empty())
    {
        return None;
    }
    let mut result = String::from("@@\n");
    for (i, line) in lines.iter().enumerate() {
        result.push(if (at..at + added).contains(&i) {
            '+'
        } else {
            ' '
        });
        result.push_str(line);
        result.push('\n');
    }
    Some(result)
}

#[derive(Debug, PartialEq)]
pub(crate) enum PatchFeedback {
    Copied(&'static str),
    Hunk(String),
}

impl PatchFeedback {
    pub(crate) fn message(&self) -> &str {
        match self {
            Self::Copied(text) => text,
            Self::Hunk(text) => text,
        }
    }
}

/// Explain a refused patch using only text in the last visible read. The
/// comparison is feedback. A new call still needs every check and approval.
pub(crate) fn patch_feedback(path: &str, patch: &str, visible: &str) -> Option<PatchFeedback> {
    if patch.len() > 8_192 {
        return None;
    }
    let hunks = parse(path, patch).ok()?;
    check_change(&hunks, patch).err()?;
    // A hunk that replaces lines with themselves says nothing about the others.
    let mut meant = hunks
        .iter()
        .filter(|hunk| hunk.lines.iter().all(|(kind, _)| *kind == Kind::Same));
    let hunk = match hunks.as_slice() {
        [hunk] => hunk,
        _ => meant.next()?,
    };
    if hunks.len() > 1 && meant.next().is_some() {
        return None;
    }
    let proposed: Vec<_> = hunk
        .lines
        .iter()
        .filter_map(|(kind, text)| (*kind != Kind::Out).then_some(text.as_str()))
        .collect();
    let old: Vec<_> = visible.lines().take(512).collect();
    if proposed.len() < 3 {
        return None;
    }
    if copied_source(patch, visible) || old.windows(proposed.len()).any(|lines| lines == proposed) {
        return Some(PatchFeedback::Copied(
            "The hunk only copied lines from the read. For an insertion, keep one unchanged line prefixed with a space and put + before each new line.",
        ));
    }
    // Require a unique location between unchanged lines. Avoid suggesting
    // removals when a model merely omitted part of the surrounding context.
    if proposed[0].trim().is_empty() {
        return None;
    }
    let mut locations = old.iter().enumerate().filter(|(_, w)| **w == proposed[0]);
    let (at, _) = locations.next()?;
    if locations.next().is_some() {
        return None;
    }
    let same = old[at..]
        .iter()
        .zip(&proposed)
        .take_while(|(a, b)| a == b)
        .count();
    let mut change = None;
    for remove in 0..=1 {
        for add in 1..=3 {
            let Some(tail) = proposed.get(same + add..) else {
                continue;
            };
            if (remove == 1 && old.get(at + same) == proposed.get(same + add - 1))
                || tail.is_empty()
                || tail[0].trim().is_empty()
                || old.get(at + same + remove..at + same + remove + tail.len()) != Some(tail)
            {
                continue;
            }
            let before = old[at + same - 1..=at + same + remove].join("\n") + "\n";
            let after = proposed[same - 1..=same + add].join("\n") + "\n";
            if change.replace((before, after)).is_some() {
                return None;
            }
        }
    }
    let (before, after) = change?;
    let diff = crate::edit_diff::format_unified_patch(&before, &after);
    if diff.is_empty() || diff.len() > 512 {
        return None;
    }
    Some(PatchFeedback::Hunk(format!(
        "A line marked as context differs from the read. If you intended that change, send this hunk with apply_patch:\n{diff}"
    )))
}

#[cfg(test)]
mod feedback_tests {
    use super::*;

    #[test]
    fn no_op_patch_recognizes_unmarked_source_indent() {
        // Debian boundary Messages 902 on bcda5f23, task-edit/1/tx_3_0001.
        let visible = "before\n    first();\n    second();\n    third();\nafter\n";
        let patch = "@@ -1,3 +1,3 @@\n    first();\n    second();\n    third();";
        assert!(check_patch("x", patch).is_err());
        assert!(marked_insertion("x", patch, visible).is_none());
        assert!(
            patch_feedback("x", patch, visible)
                .unwrap()
                .message()
                .contains("only copied")
        );
        assert!(patch_feedback("x", patch, "unrelated").is_none());
        let changed = patch.replace("second", "changed");
        assert!(patch_feedback("x", &changed, visible).is_none());
    }

    #[test]
    fn a_hunk_that_changes_nothing_does_not_hide_the_unmarked_one() {
        // Windows boundary Messages 1147 with the change stated in the task.
        let visible = "start\n};\nself.pass(part);\nrest();\ntail();\ntrue\n}\n";
        let unmarked = "@@ -1,4 +1,7 @@\n };\n if inside {\n     return false;\n }\n self.pass(part);\n rest();\n tail();";
        let idle = "\n@@ -5,3 +8,3 @@\n tail();\n-true\n+true\n }";
        let alone = patch_feedback("x", unmarked, visible).unwrap();
        assert!(
            alone
                .message()
                .contains("+if inside {\n+    return false;\n+}\n")
        );
        let both = format!("{unmarked}{idle}");
        assert!(check_patch("x", &both).is_err());
        assert_eq!(patch_feedback("x", &both, visible).as_ref(), Some(&alone));
        let reversed = format!("{}\n{unmarked}", &idle[1..]);
        assert_eq!(
            patch_feedback("x", &reversed, visible).as_ref(),
            Some(&alone)
        );
        // Two hunks that may both mean something are not guessed at.
        let twice = format!("{unmarked}\n{unmarked}");
        assert_eq!(patch_feedback("x", &twice, visible), None);
        let idle_twice = format!("{}{idle}", &idle[1..]);
        assert_eq!(patch_feedback("x", &idle_twice, visible), None);
    }

    #[test]
    fn no_op_patch_uses_only_unambiguous_read_text() {
        for rejected in ["@@\n copied", "@@\n-same\n+same"] {
            let error = check_patch("a", rejected).unwrap_err().to_string();
            assert!(error.contains("\n@@\n-    old();\n+    new();"));
        }
        let input = "@@\n begin\n inserted\n end";
        for text in ["", "begin\n", "begin\nend\nbegin\nend\n", "unrelated\n"] {
            assert_eq!(patch_feedback("a", input, text), None);
        }
        for patch in [
            "@@\n begin\n+added\n end",
            "@@\n begin\n-initial\n+new\n end",
            "@@\n begin\n@@\n end",
            "bad",
        ] {
            assert_eq!(patch_feedback("a", patch, "begin\nend\n"), None);
        }
    }

    #[test]
    fn no_op_patch_recovers_markers_only_when_the_model_resubmits() {
        // #510 Windows 8192 cold range Messages 901, task-edit/1/tx_18_0001.
        let file = "begin\n    match mode {\n        A => n.max(0),\n        B => n,\n    }\nend\n";
        let patch = "@@\n begin\n     match mode {\n         A => n.max(1),\n-        B => n,\n+        B => n,\n     }\n end";
        assert!(patched("a", Some(file), patch).is_err());
        let hint = patch_feedback("a", patch, file).unwrap();
        let (_, diff) = hint.message().split_once('\n').unwrap();
        assert_eq!(
            patched("a", Some(file), diff).unwrap(),
            file.replace("max(0)", "max(1)")
        );
    }
}

#[cfg(test)]
mod insertion_tests {
    use super::*;

    #[test]
    fn no_op_patch_requires_unique_insertion_and_complete_context() {
        let file = "a\nb\nc\nd\n";
        let patch = "@@ -9,6 +9,7 @@\n a\n b\n new\n c\n d";
        let marked = marked_insertion("x", patch, file).unwrap();
        assert_eq!(
            patched("x", Some(file), &marked).unwrap(),
            "a\nb\nnew\nc\nd\n"
        );
        for old in [
            "a\nb\nc\nd\na\nb\nc\nd\n",
            "a\nb\nnew\nc\nd\n",
            "a\nb\nold\nc\nd\n",
            "b\nc\nd\n",
        ] {
            assert!(marked_insertion("x", patch, old).is_none());
        }
        for bad in [
            patch.replace("9,7", "9,6"),
            patch.replace(" new", " b"),
            patch.replace(" new", "+new"),
            format!("{patch}\n@@\n d"),
        ] {
            assert!(marked_insertion("x", &bad, file).is_none());
        }
    }
}

#[cfg(test)]
mod refusal_tests {
    /// #510 Debian carriage Messages 902, 5dfabeea, task-edit/1: a copy of the function with no
    /// marked line, sent twice.
    #[test]
    fn a_patch_without_markers_is_offered_edit_file() {
        let patch = "@@ -1,3 +1,3 @@\n fn value() {\n     open();\n }";
        let refused = super::read("a.rs", patch).err().unwrap().to_string();
        assert!(refused.contains("changes nothing"), "{refused}");
        assert!(
            refused.contains("Or call edit_file with old_str"),
            "{refused}"
        );
    }
}

#[cfg(test)]
mod applied_tests {
    /// #510 Debian range Chat 901, bcda5f23, task-edit/1/tx_25_0001: a hunk sent again
    /// after it had applied.
    #[test]
    fn a_hunk_whose_new_lines_are_in_the_file_says_so() {
        let content = "fn value() {\n    new();\n}\n";
        let patch = "@@ -1,3 +1,3 @@\n fn value() {\n-    old();\n+    new();\n }";
        let refused = super::patched("a.rs", Some(content), patch)
            .err()
            .unwrap()
            .to_string();
        assert!(
            refused.contains("may already be in a.rs at line 1"),
            "{refused}"
        );
        assert!(refused.contains("read_file offset=1, limit=3"), "{refused}");
    }

    #[test]
    fn new_lines_found_twice_or_not_at_all_give_no_such_answer() {
        let patch = "@@ -1 +1 @@\n-    old();\n+    new();";
        for content in ["    new();\n    new();\n", "    other();\n"] {
            let refused = super::patched("a.rs", Some(content), patch)
                .err()
                .unwrap()
                .to_string();
            assert!(!refused.contains("already"), "{refused}");
        }
    }

    // #510 last_line, task-edit/1/tx_7_0001. Context on the same source
    // line belongs in one hunk even if the headers look consecutive.
    #[test]
    fn hunk_overlap_is_distinct_from_reverse_order() {
        let file = "first\nshared\nlast\n";
        let patch =
            "@@ -1,2 +1,2 @@\n-first\n+new\n shared\n@@ -3,2 +3,2 @@\n shared\n-last\n+end\n";
        let refused = super::patched("a.rs", Some(file), patch)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("overlap in a.rs at line 2"), "{refused}");
        assert!(refused.contains("one hunk"), "{refused}");
        assert!(!refused.contains("order of the file"));
        let reverse = "@@ -3 +3 @@\n-last\n+end\n@@ -1 +1 @@\n-first\n+new\n";
        let refused = super::patched("a.rs", Some(file), reverse)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("order of the file"), "{refused}");
        let adjacent = "@@ -1,2 +1,2 @@\n-first\n+new\n shared\n@@ -3 +3 @@\n-last\n+end\n";
        assert_eq!(
            super::patched("a.rs", Some(file), adjacent).unwrap(),
            "new\nshared\nend\n"
        );
    }
}
