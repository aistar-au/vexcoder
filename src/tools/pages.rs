//! A part of a file as the model gets it: one line about the part, then exactly its bytes. The file
//! is read once, in pieces of a fixed size. What does not fit is never cut out of the middle: the
//! part ends earlier, and its first line says where to read on.
use super::cursor::{self, Cursor};
use super::memory::{Memory, Room};
use super::source::{PIECE, Version, Versioner, stable};
use anyhow::{Result, anyhow, bail};
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Bytes. A page may end inside a line of this length.
const LONG_LINE: u64 = 1_000;

/// Where a part begins.
#[derive(Debug, Clone)]
pub(crate) enum Start {
    /// The first line, from 1, and the most lines.
    Line { first: usize, most: usize },
    /// Inside a line, in the file as it was. `until`: the last line that was asked for.
    Byte {
        at: u64,
        until: usize,
        version: Version,
    },
}

/// What a read returned. The text is part of the file, unchanged.
#[derive(Debug)]
pub struct FilePage {
    pub(crate) path: String,
    pub(crate) file: PathBuf,
    pub(crate) version: Version,
    /// The file.
    total: usize,
    len: u64,
    /// Bytes of the longest line before the part.
    longest: u64,
    /// The part. No line: the offset is past the end.
    at: u64,
    first: Option<usize>,
    until: usize,
    from_inside: bool,
    text: String,
    /// The text goes to the end of what was asked for.
    whole: bool,
    /// For the text.
    memory: Room,
}

/// How much of a page is shown, and where it goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) text: String,
    /// Bytes of the page.
    pub(crate) end: usize,
    pub(crate) next: Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    End,
    Line(usize),
    /// Inside the last line, right after what is shown.
    Inside,
}

/// Takes the text of the part out of the file that runs past it.
struct Taker<'a> {
    start: &'a Start,
    room: usize,
    seen: u64,
    line: usize,
    /// Bytes of the line that `pass` is in, and of the longest line that it went through.
    inside: u64,
    longest: u64,
    began: Option<(u64, usize)>,
    text: String,
    chars: usize,
    whole: bool,
}

impl Taker<'_> {
    fn until(&self) -> usize {
        match *self.start {
            Start::Line { first, most } => first.saturating_add(most.max(1) - 1),
            Start::Byte { until, .. } => until,
        }
    }

    /// False when the place of the cursor is inside a letter, so the file is another one.
    fn take(&mut self, mut part: &str) -> bool {
        if self.began.is_none() {
            let skipped = match *self.start {
                Start::Line { first, .. } => {
                    let mut ends = part.match_indices('\n').map(|(at, _)| at + 1);
                    match first - self.line {
                        0 => Some(0),
                        more => ends.nth(more - 1),
                    }
                }
                Start::Byte { at, .. } => usize::try_from(at - self.seen)
                    .ok()
                    .filter(|skipped| *skipped < part.len()),
            };
            let Some(skipped) = skipped.filter(|skipped| *skipped < part.len()) else {
                self.pass(part);
                return true;
            };
            if !part.is_char_boundary(skipped) {
                return false;
            }
            self.pass(&part[..skipped]);
            self.began = Some((self.seen, self.line));
            part = &part[skipped..];
        }
        let mut rest = part;
        while !self.whole && self.chars < self.room && !rest.is_empty() {
            let line = rest.find('\n').map_or(rest.len(), |at| at + 1);
            let line = &rest[..line];
            let left = self.room - self.chars;
            let fits = line
                .char_indices()
                .nth(left)
                .map_or(line.len(), |(at, _)| at);
            self.text.push_str(&line[..fits]);
            self.chars += line[..fits].chars().count();
            if fits < line.len() {
                break;
            }
            if line.ends_with('\n') {
                self.whole = self.line == self.until();
                self.line += 1;
            }
            self.seen += line.len() as u64;
            rest = &rest[line.len()..];
        }
        self.pass(rest);
        true
    }

    fn pass(&mut self, part: &str) {
        self.seen += part.len() as u64;
        for line in part.split_inclusive('\n') {
            self.inside += line.len() as u64;
            self.longest = self.longest.max(self.inside);
            if line.ends_with('\n') {
                self.line += 1;
                self.inside = 0;
            }
        }
    }
}

/// `room`: the most characters that a result can have. `go_on` is asked before every piece.
pub(crate) fn read(
    path: &str,
    file: &Path,
    start: &Start,
    room: usize,
    memory: &Memory,
    go_on: &dyn Fn() -> Result<()>,
) -> Result<FilePage> {
    stable(file, |source| {
        let len = source.metadata()?.len();
        page(path, file, (source, len), start, room, memory, go_on)
    })
}

fn page(
    path: &str,
    file: &Path,
    (source, len): (&mut impl Read, u64),
    start: &Start,
    room: usize,
    memory: &Memory,
    go_on: &dyn Fn() -> Result<()>,
) -> Result<FilePage> {
    // The room is taken before the text is. A letter has at most 4 bytes, and two more letters tell
    // whether the last line ends right there.
    let most = room.saturating_add(2).saturating_mul(4);
    let most = usize::try_from(len).unwrap_or(usize::MAX).min(most);
    let mut room_for_text = memory.take(most)?;
    let mut version = Versioner::default();
    let changed = || {
        anyhow!(
            "file_changed: {path} is not the file that this cursor belongs to any more. Read it again with its path and an offset."
        )
    };
    let mut taker = Taker {
        start,
        room: room.saturating_add(2),
        seen: 0,
        line: 1,
        inside: 0,
        longest: 0,
        began: None,
        text: String::with_capacity(most),
        chars: 0,
        whole: false,
    };
    let mut piece = vec![0; PIECE];
    // The start of a letter that goes on in the next piece.
    let mut kept = 0;
    let mut last = 0;
    loop {
        go_on()?;
        let count = match source.read(&mut piece[kept..]) {
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        version.update(&piece[kept..kept + count]);
        let filled = kept + count;
        let good = match std::str::from_utf8(&piece[..filled]) {
            Ok(_) => filled,
            Err(error) if error.error_len().is_none() && count > 0 => error.valid_up_to(),
            // A cursor is only given for a file that is text from its first to its last byte.
            Err(_) if matches!(start, Start::Byte { .. }) => return Err(changed()),
            Err(error) => bail!(
                "{path} is not a text file: the byte at {} is not UTF-8",
                taker.seen + error.valid_up_to() as u64
            ),
        };
        if count == 0 {
            break;
        }
        if good > 0 {
            last = piece[good - 1];
        }
        if !taker.take(std::str::from_utf8(&piece[..good])?) {
            return Err(changed());
        }
        piece.copy_within(good..filled, 0);
        kept = filled - good;
    }
    let version = version.finish(memory);
    if let Start::Byte { version: old, .. } = start
        && *old != version
    {
        return Err(changed());
    }
    let total = taker.line - usize::from(last == b'\n' || taker.seen == 0);
    let (at, first) = taker.began.unzip();
    taker.text.shrink_to_fit();
    room_for_text.follow(taker.text.capacity());
    let at = at.unwrap_or(taker.seen);
    Ok(FilePage {
        path: path.into(),
        file: file.into(),
        version,
        total,
        len: taker.seen,
        longest: taker.longest,
        memory: room_for_text,
        whole: taker.whole || at + taker.text.len() as u64 == taker.seen,
        at,
        first,
        until: taker.until(),
        from_inside: matches!(start, Start::Byte { .. }),
        text: taker.text,
    })
}

impl FilePage {
    /// Both buffers already hold a reservation in the task budget.
    #[cfg(test)]
    pub(crate) fn reserved(&self) -> usize {
        self.text.capacity() + self.version.retained()
    }

    /// The lines that the call returned.
    pub(crate) fn lines(&self) -> Option<(usize, usize)> {
        self.lines_until(self.text.len())
    }

    /// The lines that the first `end` bytes of this page are.
    pub(crate) fn lines_until(&self, end: usize) -> Option<(usize, usize)> {
        let first = self.first?;
        Some((first, self.last_line(first, end)))
    }

    fn last_line(&self, first: usize, end: usize) -> usize {
        let text = &self.text[..end];
        let ends = text.bytes().filter(|byte| *byte == b'\n').count();
        first + ends - usize::from(text.ends_with('\n'))
    }

    /// The bytes of the file that the first `end` bytes of this page are.
    pub(crate) fn span(&self, end: usize) -> Range<u64> {
        self.at..self.at + end as u64
    }

    /// Where the file goes on after the first `end` bytes.
    pub(crate) fn after(&self, end: usize) -> Option<Start> {
        let inside = self.next(self.first?, end) == Next::Inside;
        inside.then(|| Start::Byte {
            at: self.at + end as u64,
            until: self.until,
            version: self.version.clone(),
        })
    }

    pub(crate) fn let_text_go(&mut self) {
        self.text = String::new();
        self.memory.follow(0);
    }

    fn next(&self, first: usize, end: usize) -> Next {
        let last = self.last_line(first, end);
        if self.at + end as u64 == self.len {
            Next::End
        } else if self.text[..end].ends_with('\n') {
            Next::Line(last + 1)
        } else {
            Next::Inside
        }
    }

    fn head(&self, id: &str, first: usize, end: usize, named: bool, changed: bool) -> String {
        self.head_with(id, first, (end, end), self.next(first, end), named, changed)
    }

    /// `at`: the place in a cursor. It is `end`, or the most that it can be.
    fn head_with(
        &self,
        id: &str,
        first: usize,
        (end, at): (usize, usize),
        next: Next,
        named: bool,
        changed: bool,
    ) -> String {
        let last = self.last_line(first, end);
        let inside = self.from_inside || matches!(next, Next::Inside);
        let lines = match (first == last, inside) {
            (true, false) => format!("line {first}"),
            (true, true) => format!("a part of line {first}"),
            (false, false) => format!("lines {first}-{last}"),
            (false, true) => format!("lines {first}-{last}, the first in part,"),
        };
        let name = if named {
            format!("{}: ", self.path)
        } else {
            String::new()
        };
        let changed = if changed {
            "changed since the last read, "
        } else {
            ""
        };
        let next = match next {
            Next::End => "end of the file".into(),
            Next::Line(line) => format!("next offset {line}"),
            Next::Inside => {
                let cursor = Cursor { id: id.into(), at };
                format!("next cursor {cursor}")
            }
        };
        format!(
            "({name}{lines} of {}, {end} bytes from {}, version {}, {changed}{next})\n",
            self.total,
            self.at,
            self.version.name()
        )
    }

    /// False when the offset is past the end or the file is empty.
    pub(crate) fn has_lines(&self) -> bool {
        self.first.is_some()
    }

    /// The longest start of the page that has room, in whole lines when one of them fits. `id`: the
    /// call. `None` when there is no room for the first letter.
    pub(crate) fn shown(&self, id: &str, room: usize, changed: bool) -> Option<Shown> {
        let Some(first) = self.first else {
            let text = match self.total {
                0 => format!("({}: the file exists and is empty)", self.path),
                total => {
                    // Whoever counts on in letters does so because a page ended inside a line.
                    let cursor = match self.longest >= LONG_LINE {
                        true => {
                            ". An offset counts lines; the rest of a long line needs its \"next cursor\""
                        }
                        false => "",
                    };
                    format!(
                        "({}: the file has {total} lines, and the offset is past its end{cursor})",
                        self.path
                    )
                }
            };
            let next = Next::End;
            return Some(Shown { text, end: 0, next });
        };
        let shown = |end: usize, named: bool| {
            let head = self.head(id, first, end, named, changed);
            Shown {
                text: head + &self.text[..end],
                end,
                next: self.next(first, end),
            }
        };
        let fits = |shown: &Shown| shown.text.chars().count() <= room;
        // A page that is not whole ends in a line that goes on, so it is cut like any other.
        if self.whole {
            for named in [true, false] {
                let all = shown(self.text.len(), named);
                if fits(&all) {
                    return Some(all);
                }
            }
        }
        // No number of a shorter part is longer than in these heads.
        let lines = self.text.rfind('\n').map_or(0, |at| at + 1);
        let widest = |whole_lines: bool, named: bool| {
            let end = if whole_lines { lines } else { self.text.len() };
            let next = match whole_lines {
                true => Next::Line(self.total),
                false => Next::Inside,
            };
            let head = self.head_with(id, first, (end, cursor::MOST), next, named, changed);
            head.chars().count()
        };
        for whole_lines in [true, false] {
            for named in [true, false] {
                let left = room.saturating_sub(widest(whole_lines, named));
                let cut = self.text.char_indices().nth(left);
                let cut = cut.map_or(self.text.len(), |(at, _)| at);
                let mut end = match whole_lines {
                    true => self.text[..cut].rfind('\n').map_or(0, |at| at + 1),
                    false => cut,
                };
                // The two letters of a line end stay together.
                if self.text[..end].ends_with('\r') && !self.text[end..].is_empty() {
                    end -= usize::from(self.text[end..].starts_with('\n'));
                }
                if end > 0 {
                    let part = shown(end, named);
                    debug_assert!(fits(&part), "{room}: {}", part.text);
                    return Some(part);
                }
            }
        }
        None
    }

    #[cfg(test)]
    pub(crate) fn text(&self) -> String {
        let id = cursor::id_of("");
        self.shown(&id, usize::MAX, false)
            .map_or_else(String::new, |shown| shown.text)
    }
}

#[cfg(test)]
#[path = "pages_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pages_ends_tests.rs"]
mod ends_tests;
