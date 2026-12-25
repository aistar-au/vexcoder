//! The part of a file that goes into the prompt, in whole lines. When there is less room than before,
//! the part ends earlier and the next offset moves back with it. It is made again from what the
//! call returned, never from the text that was already shortened.
use super::{history::truncate_for_history, state::ConversationManager};
use crate::tool_preview::read_file_path;
use serde_json::Value;

#[derive(Debug)]
pub(super) struct ReadPage {
    path: String,
    /// The first and the last line that the call returned, and how many the file has.
    lines: (usize, usize),
    total: usize,
    /// With their numbers in front.
    text: Vec<String>,
}

impl ReadPage {
    /// `None` for a note in place of lines.
    fn new(input: &Value, output: &str) -> Option<Self> {
        let path = read_file_path(input)?;
        let part = output.strip_prefix("(showing lines ");
        let (lines, total, text) = match part.and_then(|rest| rest.split_once('\n')) {
            Some((head, text)) => {
                let (lines, rest) = head.split_once(" of ")?;
                let (first, last) = lines.split_once('-')?;
                let total = rest.split([',', ')']).next()?.parse().ok()?;
                ((first.parse().ok()?, last.parse().ok()?), total, text)
            }
            None if output.starts_with("    1\t") => {
                let total = output.split('\n').count();
                ((1, total), total, output)
            }
            None => return None,
        };
        let text: Vec<String> = text.split('\n').map(String::from).collect();
        (text.len() == lines.1 + 1 - lines.0).then_some(Self {
            path,
            lines,
            total,
            text,
        })
    }

    /// At most `room` characters, and the last line that is shown whole.
    fn within(&self, room: usize) -> (String, usize) {
        let Self { path, total, .. } = self;
        let first = self.lines.0;
        let shown = |last: usize| {
            let next = match last < *total {
                true => format!(", next offset {}", last + 1),
                false => String::new(),
            };
            let lines = self.text[..=last - first].join("\n");
            let part = format!("lines {first}-{last} of {total}");
            let bare = format!("(showing {part}{next})\n{lines}");
            (
                format!("Read {path} {part}.\n--- {path} {part} ---\n{bare}\n--- end ---"),
                bare,
            )
        };
        for last in (first..=self.lines.1).rev() {
            let (framed, bare) = shown(last);
            if let Some(text) = [framed, bare]
                .into_iter()
                .find(|t| t.chars().count() <= room)
            {
                return (text, last);
            }
        }
        let next = match first < *total {
            true => format!(", next offset {}", first + 1),
            false => String::new(),
        };
        let head = format!("(only a part of line {first} of {total}{next})\n");
        let left = room.saturating_sub(head.len());
        let text = head + &truncate_for_history(&self.text[0], left);
        (text.chars().take(room).collect(), first - 1)
    }
}

impl ConversationManager {
    /// `shown`: the result as it is without a limit.
    pub(super) fn page_of_read(
        &mut self,
        id: &str,
        input: &Value,
        output: &str,
        shown: String,
        room: usize,
    ) -> String {
        let Some(page) = ReadPage::new(input, output) else {
            return truncate_for_history(&shown, room);
        };
        self.read_pages.insert(id.into(), page);
        self.shorter_read(id, &shown, room).unwrap_or(shown)
    }

    /// `None` when `shown` fits or is no part of a file.
    pub(super) fn shorter_read(&self, id: &str, shown: &str, room: usize) -> Option<String> {
        let page = self.read_pages.get(id)?;
        if shown.chars().count() <= room {
            return None;
        }
        let (text, last) = page.within(room);
        if let Ok(Some(path)) = self.tool_operator.existing_path(&page.path) {
            self.tool_operator.reads().shorten(&path, page.lines, last);
        }
        Some(text)
    }
}
