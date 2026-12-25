//! `compare_records`: which results a call names, and the pages of what the comparison found. The
//! comparison runs once. A page is made from what it found, and it ends with a whole line.
use super::ConversationManager;
use super::git_output;
use crate::runtime::task_document::PulseEntry;
use crate::tools::cursor::{self, Cursor};
use crate::tools::records::Comparison;
use crate::tools::source::Version;
use anyhow::{Result, bail};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};

pub(super) const COMPARE: &str = "compare_records";
/// Comparisons that can still be read on.
const MOST_COMPARISONS: usize = 4;

/// What a call wants to compare.
#[derive(Debug)]
pub(super) enum Input {
    /// A file that was read in this task, as it was then.
    File { path: String, version: Version },
    /// The whole result of a Git tool.
    Saved { name: String, text: String },
}

/// What a call of the tool gave: something new, or where another page begins.
#[derive(Debug)]
pub(super) enum Compared {
    New(Box<Comparison>),
    More(String, usize),
}

#[derive(Debug)]
struct Kept {
    id: String,
    found: Box<Comparison>,
    task: Option<String>,
    /// Where a page began, and where the next one does.
    issued: BTreeMap<usize, usize>,
}

#[derive(Debug, Default)]
pub(super) struct Comparisons {
    kept: VecDeque<Kept>,
    /// The page that a call returned.
    pages: HashMap<String, (String, usize)>,
}

impl ConversationManager {
    /// The results that `left` and `right` name. Only memory is looked at.
    pub(super) fn inputs_of_comparison(&self, input: &Value) -> Result<[Input; 2]> {
        let named = |field: &str| self.input_of_comparison(input[field].as_str().unwrap_or(""));
        Ok([named("left")?, named("right")?])
    }

    fn input_of_comparison(&self, name: &str) -> Result<Input> {
        let name = name.trim();
        let id = Cursor::parse(name).map_or_else(|| name.to_string(), |cursor| cursor.id);
        if let Some((path, version)) = self.read_pages.file_named(name, &id, self.task_id()) {
            return Ok(Input::File { path, version });
        }
        let entries = self.task_doc.iter().flat_map(|doc| {
            let pulses = doc.active_pulse.iter().map(|pulse| &pulse.entries);
            pulses.chain(doc.completed_turns.iter().map(|pulse| &pulse.entries))
        });
        let text = entries.flatten().find_map(|entry| match entry {
            PulseEntry::ToolResult {
                tool_call_id,
                tool_name: Some(tool),
                output,
                is_error: false,
                ..
            } if *tool_call_id == id && git_output::original(tool) => Some(output.clone()),
            _ => None,
        });
        match text {
            Some(text) => Ok(Input::Saved {
                name: name.into(),
                text,
            }),
            None => bail!(
                "reference_unknown: {name}. Name a file that read_file has read in this task, or the cursor of a long Git result."
            ),
        }
    }

    /// The page after one that was shown.
    pub(super) fn next_of_comparison(&self, input: &Value) -> Result<Compared> {
        let text = input["cursor"].as_str().unwrap_or_default();
        let Some(cursor) = Cursor::parse(text) else {
            bail!("cursor_malformed: {text}");
        };
        let mut kept = self.comparisons.kept.iter();
        let kept = kept.find(|kept| kept.id == cursor.id && kept.task.as_ref() == self.task_id());
        let Some(kept) = kept else {
            bail!(
                "cursor_unknown: {cursor}. It is no comparison that is still kept. Compare again."
            );
        };
        if !kept.issued.values().any(|next| *next == cursor.at) {
            bail!("cursor_not_issued: no result ended at {cursor}. Compare again.");
        }
        Ok(Compared::More(cursor.id, cursor.at))
    }

    pub(super) fn keep_comparison(&mut self, call: &str, compared: Compared) {
        let call = cursor::id_of(call);
        let page = match compared {
            Compared::More(id, from) => (id, from),
            Compared::New(found) => {
                let kept = Kept {
                    id: call.clone(),
                    found,
                    task: self.task_id().cloned(),
                    issued: BTreeMap::new(),
                };
                let all = &mut self.comparisons;
                all.kept.retain(|kept| kept.id != call);
                all.kept.push_back(kept);
                if all.kept.len() > MOST_COMPARISONS {
                    all.kept.pop_front();
                }
                let known: Vec<&str> = all.kept.iter().map(|kept| kept.id.as_str()).collect();
                all.pages.retain(|_, (id, _)| known.contains(&id.as_str()));
                (call.clone(), 0)
            }
        };
        self.comparisons.pages.insert(call, page);
    }

    /// The page of this call, with at most `room` letters.
    pub(super) fn show_comparison(&mut self, call: &str, room: usize) -> Option<String> {
        let (id, from) = self.comparisons.pages.get(&cursor::id_of(call))?.clone();
        let mut kept = self.comparisons.kept.iter_mut();
        let kept = kept.find(|kept| kept.id == id)?;
        let Some((text, next)) = page(&kept.found, &id, from, room) else {
            kept.issued.remove(&from);
            let text = "page_too_small: there was no room for a difference. Compare them alone.";
            return Some(text.chars().take(room).collect());
        };
        match next {
            Some(next) => kept.issued.insert(from, next),
            None => kept.issued.remove(&from),
        };
        Some(text)
    }

    pub(super) fn task_id(&self) -> Option<&String> {
        self.task_doc.as_ref().map(|doc| &doc.info.id)
    }
}

/// The text and where the next page begins. Nothing when not one line fits.
fn page(found: &Comparison, id: &str, from: usize, room: usize) -> Option<(String, Option<usize>)> {
    let total = found.lines.len();
    let head = |to: usize| {
        let next = match to < total {
            true => format!("next cursor {id}:{to}"),
            false => "end".into(),
        };
        match total {
            0 => format!("({}, {next})", found.totals),
            _ => format!(
                "({}; differences {}-{to} of {total}, {next})",
                found.totals,
                from + 1
            ),
        }
    };
    // The first line of a page is never longer than with the greatest number.
    let mut left = room.checked_sub(head(total).len().max(head(total.saturating_sub(1)).len()))?;
    let mut to = from;
    for line in &found.lines[from..] {
        let Some(less) = left.checked_sub(line.chars().count() + 1) else {
            break;
        };
        left = less;
        to += 1;
    }
    if to == from && total > 0 {
        return None;
    }
    let mut text = head(to);
    for line in &found.lines[from..to] {
        text.push('\n');
        text += line;
    }
    Some((text, (to < total).then_some(to)))
}
