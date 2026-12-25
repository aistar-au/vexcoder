//! Looks for plain text in a file of any length. The file goes by in pieces of a fixed size, and a
//! line is only taken as far as it is shown.
use super::source::{PIECE, stable};
use aho_corasick::{AhoCorasick, AhoCorasickBuilder};
use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The most bytes that are shown of one line.
pub(crate) const MOST_SHOWN: usize = 2_000;
/// A file with a zero this near to its start is no text.
const PROBE: usize = 8 * 1024;

pub(crate) type GoOn<'a> = &'a dyn Fn() -> Result<()>;

/// A line with the text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Hit {
    pub(crate) line: usize,
    pub(crate) text: String,
}

/// Case counts only when the text has a capital. A match is inside one line.
pub(crate) struct Literal {
    matcher: AhoCorasick,
    /// Letters outside of ASCII have two cases too, so the file is compared in lower case.
    folded: bool,
    /// Bytes that go along to the next piece, so that a match between the two is found.
    keep: usize,
    several_lines: bool,
}

/// A piece of the file with the end of the piece before.
pub(crate) struct Window<'a> {
    pub(crate) text: &'a str,
    /// What is before this was in the last window too.
    pub(crate) new: usize,
    /// Where the window begins in the file.
    pub(crate) at: u64,
}

/// `see` tells whether to go on. A file that is not UTF-8 is an error.
pub(crate) fn windows(
    file: &mut impl Read,
    keep: usize,
    go_on: GoOn<'_>,
    see: &mut dyn FnMut(Window<'_>) -> Result<bool>,
) -> Result<()> {
    let mut buffer = vec![0; keep + 4 + PIECE];
    // `buffer[..new]` was seen, `buffer[new..filled]` is the start of a letter.
    let (mut new, mut filled, mut at) = (0, 0, 0_u64);
    loop {
        go_on()?;
        let count = match file.read(&mut buffer[filled..]) {
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        filled += count;
        let good = match std::str::from_utf8(&buffer[new..filled]) {
            Ok(_) => filled,
            Err(error) if error.error_len().is_none() && count > 0 => new + error.valid_up_to(),
            Err(_) => bail!("not UTF-8"),
        };
        if count == 0 {
            return Ok(());
        }
        let text = std::str::from_utf8(&buffer[..good])?;
        if good > new && !see(Window { text, new, at })? {
            return Ok(());
        }
        let mut from = good.saturating_sub(keep);
        while !text.is_char_boundary(from) {
            from -= 1;
        }
        buffer.copy_within(from..filled, 0);
        at += from as u64;
        (new, filled) = (good - from, filled - from);
    }
}

fn lower(letter: char) -> impl Iterator<Item = char> {
    // The same letter has another form at the end of a word.
    letter.to_lowercase().map(|one| match one {
        'ς' => 'σ',
        one => one,
    })
}

/// Counts the lines up to a place that only moves on.
#[derive(Default)]
pub(crate) struct Lines {
    counted: u64,
    /// Line ends before `counted`, and where the last of these lines began.
    ends: usize,
    began: u64,
}

impl Lines {
    /// The number of the line at `to`. A place before the last one is on the same line.
    pub(crate) fn at(&mut self, window: &Window<'_>, to: usize) -> usize {
        let from = usize::try_from(self.counted.saturating_sub(window.at)).unwrap_or(usize::MAX);
        if from < to {
            let part = &window.text.as_bytes()[from..to];
            let ends = part.iter().filter(|byte| **byte == b'\n').count();
            if ends > 0 {
                let last = part.iter().rposition(|byte| *byte == b'\n').unwrap_or(0);
                self.ends += ends;
                self.began = window.at + (from + last + 1) as u64;
            }
            self.counted = window.at + to as u64;
        }
        self.ends + 1
    }
}

/// A line that has the text: its number, its start and the first match in it.
struct Place {
    line: usize,
    began: u64,
    found: u64,
}

impl Literal {
    pub(crate) fn new(text: &str) -> Result<Self> {
        let any_case = !text.chars().any(char::is_uppercase);
        let folded = any_case && !text.is_ascii();
        let wanted = match folded {
            true => text.chars().flat_map(lower).collect(),
            false => text.to_string(),
        };
        let matcher = AhoCorasickBuilder::new()
            .ascii_case_insensitive(any_case)
            .build([&wanted])
            .context("Failed to build literal search matcher")?;
        // A capital can be longer than its small letter.
        let keep = wanted.len() * 4;
        Ok(Self {
            matcher,
            folded,
            keep,
            several_lines: text.contains('\n'),
        })
    }

    /// Where the matches begin that end in the new part of the window.
    fn matches(&self, window: &Window<'_>) -> Vec<usize> {
        let mut found = Vec::new();
        // One for each line is enough.
        let mut last_end = None;
        let mut add = |start: usize| {
            let same_line = |last: usize| !window.text[last..start].contains('\n');
            if !last_end.is_some_and(same_line) {
                found.push(start);
            }
            last_end = Some(start);
        };
        if !self.folded {
            let all = self.matcher.find_iter(window.text);
            all.filter(|hit| hit.end() > window.new)
                .for_each(|hit| add(hit.start()));
            return found;
        }
        let mut text = String::with_capacity(window.text.len());
        // For every letter: where it ends in lower case, and where it begins in the file.
        let mut starts = Vec::new();
        for (at, letter) in window.text.char_indices() {
            starts.push((text.len(), at));
            text.extend(lower(letter));
        }
        for hit in self.matcher.find_iter(&text) {
            let last = starts.partition_point(|(folded, _)| *folded < hit.end());
            let end = starts.get(last).map_or(window.text.len(), |(_, at)| *at);
            if end > window.new {
                let first = starts.partition_point(|(folded, _)| *folded <= hit.start());
                add(starts[first.saturating_sub(1)].1);
            }
        }
        found
    }

    /// The first `most` lines with the text.
    #[cfg(test)]
    pub(crate) fn hits(&self, path: &Path, most: usize, go_on: GoOn<'_>) -> Result<Vec<Hit>> {
        Ok(self.hits_within(path, (most, usize::MAX), go_on)?.0)
    }

    /// The first lines with the text, at most so many of them and about so many bytes, and whether
    /// there can be more. No lines of a file that is no text.
    pub(crate) fn hits_within(
        &self,
        path: &Path,
        (most, most_bytes): (usize, usize),
        go_on: GoOn<'_>,
    ) -> Result<(Vec<Hit>, bool)> {
        if self.several_lines {
            return Ok((Vec::new(), false));
        }
        stable(path, |file| {
            let mut places: Vec<Place> = Vec::new();
            let mut lines = Lines::default();
            windows(file, self.keep, go_on, &mut |window| {
                if window.at == 0 && window.new == 0 {
                    let start = window.text.as_bytes();
                    if start[..start.len().min(PROBE)].contains(&0) {
                        return Ok(false);
                    }
                }
                for start in self.matches(&window) {
                    let line = lines.at(&window, start);
                    if places.last().is_none_or(|last| last.line != line) {
                        let (began, found) = (lines.began, window.at + start as u64);
                        places.push(Place { line, began, found });
                    }
                    if places.len() > most {
                        return Ok(false);
                    }
                }
                lines.at(&window, window.text.len());
                Ok(true)
            })?;
            // One more than was asked for tells that there is more.
            let mut more = places.len() > most;
            places.truncate(most);
            let (mut hits, mut bytes) = (Vec::new(), 0);
            for Place { line, began, found } in places {
                if bytes >= most_bytes {
                    more = true;
                    break;
                }
                go_on()?;
                let text = shown(file, began, found)?;
                bytes += text.len();
                hits.push(Hit { line, text });
            }
            Ok((hits, more))
        })
    }
}

/// The line that begins at `began`, or its part around `found` when it is long.
fn shown(file: &mut File, began: u64, found: u64) -> Result<String> {
    let half = (MOST_SHOWN / 2) as u64;
    let from = if found - began < half {
        began
    } else {
        found - half
    };
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::with_capacity(MOST_SHOWN + 1);
    file.take(MOST_SHOWN as u64 + 1).read_to_end(&mut bytes)?;
    let mut end = bytes.iter().skip((found - from) as usize);
    let end = end.position(|byte| *byte == b'\n');
    let end = end.map(|end| end + (found - from) as usize);
    let ends = end.is_some() || bytes.len() <= MOST_SHOWN;
    let mut end = end.unwrap_or(bytes.len().min(MOST_SHOWN));
    let letter = |at: usize| bytes.get(at).is_none_or(|byte| byte & 0xC0 != 0x80);
    let mut first = 0;
    while !letter(first) {
        first += 1;
    }
    while !letter(end) {
        end -= 1;
    }
    if ends && bytes[first..end].ends_with(b"\r") {
        end -= 1;
    }
    let text = std::str::from_utf8(&bytes[first..end])?;
    if from == began && ends {
        return Ok(text.into());
    }
    let (first, end) = (from - began + first as u64, from - began + end as u64);
    Ok(format!("{text} [bytes {first}-{end} of a long line]"))
}

/// The start of a line of the file.
pub(crate) fn line(path: &Path, number: usize, go_on: GoOn<'_>) -> Result<String> {
    stable(path, |file| {
        let mut lines = Lines::default();
        let mut began = (number == 1).then_some(0);
        windows(file, 0, go_on, &mut |window| {
            let before = lines.ends;
            if began.is_none() {
                let bytes = window.text.as_bytes();
                let ends = bytes.iter().enumerate().filter(|(_, byte)| **byte == b'\n');
                let end = ends.map(|(at, _)| at).nth(number - 2 - before);
                began = end.map(|end| window.at + end as u64 + 1);
            }
            lines.at(&window, window.text.len());
            Ok(began.is_none())
        })?;
        began.map_or(Ok(String::new()), |began| shown(file, began, began))
    })
}

/// Bytes and lines of a text.
pub(crate) fn size(path: &Path) -> Result<(u64, usize)> {
    stable(path, |file| {
        let (mut bytes, mut lines, mut open) = (0, 0, false);
        windows(file, 0, &|| Ok(()), &mut |window| {
            bytes += window.text.len() as u64;
            lines += window.text.bytes().filter(|byte| *byte == b'\n').count();
            open = !window.text.ends_with('\n');
            Ok(true)
        })?;
        Ok((bytes, lines + usize::from(open)))
    })
}

/// Gives at most so many bytes at a time.
#[cfg(test)]
pub(crate) struct Pieces<'a>(pub(crate) &'a [u8], pub(crate) usize);

#[cfg(test)]
impl Read for Pieces<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let most = self.1.min(buffer.len());
        self.0.read(&mut buffer[..most])
    }
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
