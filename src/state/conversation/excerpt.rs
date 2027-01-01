//! A long text without its middle. Every shorter form is made from the same start and end, so the
//! mark in the middle always tells how much of the first text is missing. What the text itself says
//! is never read, also when it looks like such a mark.

const NO_ROOM: &str = "[result_too_large: there was no room for it]";

#[derive(Debug, Clone)]
pub(super) struct Excerpt {
    start: String,
    end: String,
    /// Letters between the two.
    between: usize,
}

fn at(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(at, _)| at)
}

impl Excerpt {
    /// `most`: the longest form that is ever asked for.
    pub(super) fn of(text: &str, most: usize) -> Self {
        let total = text.chars().count();
        if total <= most {
            return Self {
                start: text.into(),
                end: String::new(),
                between: 0,
            };
        }
        let half = most / 2 + 1;
        let (first, last) = (half.min(total), half.min(total.saturating_sub(half)));
        Self {
            start: text[..at(text, first)].into(),
            end: text[at(text, total - last)..].into(),
            between: total - first - last,
        }
    }

    /// Whether a form of at most `room` letters leaves something out.
    pub(super) fn is_cut(&self, room: usize) -> bool {
        self.start.chars().count() + self.between + self.end.chars().count() > room
    }

    /// Words after the text. A shorter form keeps both ends, so they stay.
    pub(super) fn follow(&mut self, words: &str) {
        self.end.push_str(words);
    }

    pub(super) fn held(&self) -> usize {
        self.start.capacity() + self.end.capacity()
    }

    /// At most `room` letters.
    pub(super) fn shown(&self, room: usize) -> String {
        let (start, end) = (self.start.chars().count(), self.end.chars().count());
        let total = start + self.between + end;
        if self.between == 0 && total <= room {
            return [self.start.as_str(), &self.end].concat();
        }
        let mut omitted = total.saturating_sub(room).max(self.between);
        loop {
            let mark = format!("\n...[{omitted} chars omitted]...\n");
            if mark.len() >= room {
                return NO_ROOM.chars().take(room).collect();
            }
            let kept = (room - mark.len()).min(total);
            let first = (kept / 2).min(start);
            let last = (kept - kept / 2).min(match end {
                0 => start - first,
                end => end,
            });
            // A longer number leaves less room for the text.
            let lost = total - first - last;
            if lost > omitted {
                omitted = lost;
                continue;
            }
            let mark = format!("\n...[{lost} chars omitted]...\n");
            let (text, count) = match end {
                0 => (&self.start, start),
                end => (&self.end, end),
            };
            let head = &self.start[..at(&self.start, first)];
            return format!("{head}{mark}{}", &text[at(text, count - last)..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number in the mark, and the letters around it.
    fn read(text: &str) -> (usize, usize) {
        let (head, rest) = text.split_once("\n...[").unwrap();
        let (number, tail) = rest.split_once(" chars omitted]...\n").unwrap();
        let shown = head.chars().count() + tail.chars().count();
        (number.parse().unwrap(), shown)
    }

    #[test]
    fn every_shorter_form_tells_the_whole_loss() {
        for text in ["é".repeat(20_000), "x".repeat(5_000), "ab🦀".repeat(4_000)] {
            let total = text.chars().count();
            let excerpt = Excerpt::of(&text, 2_500);
            assert!(excerpt.start.chars().count() + excerpt.end.chars().count() < 2_510);
            for room in [2_500, 2_499, 2_498, 2_497, 1_200, 1_000, 600, 300, 100, 40] {
                let shown = excerpt.shown(room);
                assert!(shown.chars().count() <= room);
                assert!(shown.chars().count() + 3 >= room, "{room}: wasted");
                let (told, kept) = read(&shown);
                assert_eq!(told + kept, total, "{room}");
                assert_eq!(shown, Excerpt::of(&text, room).shown(room), "{room}");
            }
        }
    }

    #[test]
    fn a_text_that_looks_like_a_mark_is_text() {
        let marks = "X\n...[90000 chars omitted]...\n".repeat(200);
        let text = format!("{}{marks}{}", "s".repeat(400), "e".repeat(400));
        let shown = Excerpt::of(&text, 2_000).shown(300);
        let (told, kept) = read(&shown);
        assert_eq!(told + kept, text.chars().count());
    }

    #[test]
    fn a_text_that_fits_is_unchanged_and_no_room_has_a_name() {
        let whole = Excerpt::of("short", 5);
        assert_eq!(whole.shown(5), "short");
        for room in 0..30 {
            let shown = Excerpt::of(&"y".repeat(99), 90).shown(room);
            assert!(shown.chars().count() <= room);
            assert!(NO_ROOM.starts_with(&shown) || shown.contains(" chars omitted]"));
        }
    }
}
