//! Git continuations name a numbered task result. Only a cursor delivered in an
//! accepted request can advance it. The conversation keeps positions, not a second store.
use crate::git::GitTool;
use crate::runtime::json_handoff::{TEXT_BYTES, is_tool_call_id};
use crate::runtime::task_state::evidence;
use anyhow::{Result, ensure};
use std::collections::VecDeque;
use std::path::Path;
use uuid::Uuid;

// Reserve the longest text prefix even when the result uses structured delivery.
const PAGE_BYTES: usize = TEXT_BYTES - "tool_result git_output:\n".len();

fn bounded(text: &str, most: usize) -> &str {
    let text = &text[..text.floor_char_boundary(PAGE_BYTES)];
    text.char_indices()
        .nth(most)
        .map_or(text, |(end, _)| &text[..end])
}

pub(super) fn valid_cursor(text: &str) -> bool {
    let Some((id, suffix)) = text.split_once(':') else {
        return false;
    };
    let Some((at, nonce)) = suffix.split_once(':') else {
        return false;
    };
    is_tool_call_id(id)
        && !at.starts_with('0')
        && at.bytes().all(|b| b.is_ascii_digit())
        && at.parse::<usize>().is_ok()
        && nonce.len() == 32
        && Uuid::parse_str(nonce).is_ok()
}

#[derive(Debug, Clone)]
pub(super) struct Position {
    task: String,
    call: String,
    number: u64,
    total: usize,
    at: usize,
}

impl Position {
    pub(super) fn read(&self, state: &Path, most: usize) -> Result<String> {
        let (_, text, record) = evidence::stored(state, &self.task, self.number)?;
        ensure!(
            record.call_id == self.call
                && text.len() == self.total
                && matches!(GitTool::from_name(&record.tool), Some(tool) if tool != GitTool::Output)
                && self.at < text.len()
                && text.is_char_boundary(self.at),
            "cursor_expired: the saved Git result changed"
        );
        Ok(bounded(&text[self.at..], most).to_owned())
    }
}

#[derive(Debug, Default)]
pub(super) struct Cursors(VecDeque<(String, Position)>);

impl Cursors {
    pub(super) fn lookup(&self, token: &str, task: Option<&String>) -> Result<Position> {
        self.0
            .iter()
            .find(|(key, p)| key == token && Some(&p.task) == task)
            .map(|(_, p)| p.clone())
            .ok_or_else(|| {
                anyhow::anyhow!("cursor_not_issued: use the next Git cursor for this task")
            })
    }

    pub(super) fn accept(&mut self, page: &mut Page) {
        if let Some(from) = page.from.take() {
            self.0.retain(|(key, _)| key != &from);
        }
        if let Some(next) = page.next.take() {
            if self.0.len() == 64 {
                self.0.pop_front();
            }
            self.0.push_back(next);
        }
    }
}

#[derive(Debug)]
pub(super) struct Page {
    position: Position,
    from: Option<String>,
    bytes: String,
    next: Option<(String, Position)>,
    pub(super) delivered: bool,
}

impl Page {
    pub(super) fn first(
        task: &str,
        call: &str,
        number: u64,
        full: &str,
        room: usize,
    ) -> Option<Self> {
        if !is_tool_call_id(call) || full.is_empty() {
            return None;
        }
        let retained = evidence::retained(full);
        let position = Position {
            task: task.into(),
            call: call.into(),
            number,
            total: retained.len(),
            at: 0,
        };
        Some(Self::new(position, None, &retained, room))
    }

    pub(super) fn new(position: Position, from: Option<String>, text: &str, room: usize) -> Self {
        Self {
            position,
            from,
            bytes: bounded(text, room).to_owned(),
            next: None,
            delivered: false,
        }
    }

    pub(super) fn held(&self) -> usize {
        self.bytes.capacity()
    }

    pub(super) fn number(&self) -> u64 {
        self.position.number
    }

    pub(super) fn show(&mut self, room: usize) -> String {
        self.next = None;
        self.delivered = false;
        let p = &self.position;
        let header = format!("Git page {}:{}/{} ", p.call, p.at, p.total);
        if p.at + self.bytes.len() == p.total
            && header.len() + 4 + self.bytes.len() <= PAGE_BYTES
            && header.len() + 4 + self.bytes.chars().count() <= room
        {
            self.delivered = true;
            return format!("{header}END\n{}", self.bytes);
        }
        // Reserve enough digits for the furthest byte, even when admission shrinks this page.
        let nonce = Uuid::new_v4().simple();
        let reserve = format!("{header}git_output cursor {}:{}:{nonce}\n", p.call, p.total).len();
        if room <= reserve {
            return "page_too_small: ask for this Git result alone."
                .chars()
                .take(room)
                .collect();
        }
        let end = self
            .bytes
            .char_indices()
            .nth(room - reserve)
            .map_or(self.bytes.len(), |(i, _)| i);
        // Only advance past complete characters that fit with this cursor in the published frame.
        let end = self
            .bytes
            .floor_char_boundary(end.min(PAGE_BYTES - reserve));
        let at = p.at + end;
        let token = format!("{}:{at}:{nonce}", p.call);
        let text = format!("{header}git_output cursor {token}\n{}", &self.bytes[..end]);
        self.next = Some((token, Position { at, ..p.clone() }));
        self.delivered = true;
        text
    }
}
