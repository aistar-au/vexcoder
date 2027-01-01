//! The results of a round: what goes into the prompt of each call, how it gets shorter when there is
//! no room, and what the conversation keeps of the files that were read. A shorter form is always
//! made from what the call returned, never from a text that was shortened before.
use super::ConversationManager;
use super::ConversationStreamUpdate;
use super::admission::is_result_text;
use super::comparisons::{COMPARE, Comparisons};
use super::core::CompletedToolCall;
use super::excerpt::Excerpt;
use super::git_output::{Cursors, Page};
use super::history::is_previewed;
use super::old_reads::CLEARED;
use super::prompt_log::RewriteCause;
use crate::git::GitTool;
use crate::runtime::task_document::PulseEntry;
use crate::runtime::task_state::evidence;
use crate::state::stream_block::{StreamBlock, ToolStatus};
use crate::tools::FilePage;
use crate::tools::cursor::{self, Cursor};
use crate::tools::pages::{Next, Shown, Start};
use crate::tools::pulse_ledger::Delivery;
use crate::tools::source::Version;
use crate::types::{ApiMessage, Content, ContentBlock};
use anyhow::{Result, anyhow, bail};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use tokio::sync::mpsc;

/// As many as the list of reads has.
const MOST_PAGES: usize = 64;

/// The start of the result of a read whose text is in the prompt already.
pub(super) const NO_CHANGES: &str = "No changes since last read of ";

/// Before the result of a read that was asked for in the text.
const READ_IN_TEXT: &str = "tool_result read_file:\n";

#[derive(Debug)]
enum Reading {
    Closed,
    /// The model learns the cursor with the next request.
    Offered(usize, Start),
    Open(usize, Start),
    Used(usize),
}

/// A part of a file that was read. The text is only kept while it is in the prompt.
#[derive(Debug)]
struct HeldPage {
    page: FilePage,
    room: usize,
    changed: bool,
    in_prompt: bool,
    reading: Reading,
    /// The part with the cursor that led here.
    from: Option<String>,
    task: Option<String>,
}

impl HeldPage {
    fn shown(&self, id: &str) -> Option<Shown> {
        self.page.shown(id, self.room, self.changed)
    }
}

/// A read whose text the prompt had already, so its result only says so.
#[derive(Debug)]
struct KnownRead {
    id: String,
    /// A later delivery of the same bytes cannot justify a reference to an earlier result.
    source: String,
    /// Has its text until the model has answered.
    page: FilePage,
    room: usize,
    bytes: Range<u64>,
    said: String,
    answered: bool,
    from: Option<String>,
    task: Option<String>,
}

/// By the name that a cursor has.
#[derive(Debug, Default)]
pub(super) struct HeldPages {
    pub(super) git: Cursors,
    pages: HashMap<String, HeldPage>,
    known: Vec<KnownRead>,
    #[cfg(test)]
    known_peak: (usize, usize),
    order: VecDeque<String>,
}

impl HeldPages {
    pub(super) fn compare_patch<T>(
        &self,
        input: &Value,
        task: Option<&String>,
        compare: fn(&str, &str, &str) -> Option<T>,
    ) -> Option<T> {
        let path = input["path"].as_str()?;
        let patch = input["patch"].as_str()?;
        let (id, held) = self.order.iter().rev().find_map(|id| {
            let held = self.pages.get(id)?;
            (held.page.path == path && held.task.as_ref() == task).then_some((id, held))
        })?;
        if !held.in_prompt {
            return None;
        }
        let shown = held.shown(id)?;
        let (_, visible) = shown.text.split_once('\n')?;
        compare(path, patch, visible)
    }

    /// The last read of a file that a call names as it did then, or by the name in a cursor.
    pub(super) fn file_named(
        &self,
        path: &str,
        id: &str,
        task: Option<&String>,
    ) -> Option<(String, Version)> {
        let mut read = self.order.iter().rev();
        read.find_map(|call| {
            let held = self.pages.get(call)?;
            let named = held.page.path == path || call == id;
            (named && held.task.as_ref() == task)
                .then(|| (held.page.path.clone(), held.page.version.clone()))
        })
    }

    /// Charge capacity, including unused slots. The text and version have their own reservations.
    pub(super) fn known_bytes(&self) -> usize {
        let buffers = self.known.iter().map(|read| {
            read.id.capacity()
                + read.source.capacity()
                + read.said.capacity()
                + read.page.path.capacity()
                + read.page.file.capacity()
                + read.from.as_ref().map_or(0, String::capacity)
                + read.task.as_ref().map_or(0, String::capacity)
        });
        self.known.capacity() * size_of::<KnownRead>() + buffers.sum::<usize>()
    }

    fn remember(&mut self, read: KnownRead) {
        self.known.push(read);
        #[cfg(test)]
        {
            let reserved: usize = self.known.iter().map(|read| read.page.reserved()).sum();
            self.known_peak.0 = self.known_peak.0.max(self.known.len());
            self.known_peak.1 = self.known_peak.1.max(self.known_bytes() + reserved);
        }
    }

    #[cfg(test)]
    pub(super) fn known_stats(&self) -> (usize, usize) {
        self.known_peak
    }

    /// Lets the parts go that are not in the prompt. Their cursors have expired then.
    pub(super) fn drop_unused(&mut self) {
        self.pages.retain(|_, held| held.in_prompt);
        self.order.retain(|id| self.pages.contains_key(id));
    }

    /// Gives the name of a page that had to go.
    fn insert(&mut self, id: String, page: HeldPage) -> Option<String> {
        if self.pages.insert(id.clone(), page).is_none() {
            self.order.push_back(id);
        }
        let gone = match self.order.len() > MOST_PAGES {
            true => self.order.pop_front()?,
            false => return None,
        };
        self.pages.remove(&gone);
        Some(gone)
    }
}

#[derive(Debug)]
enum Body {
    Text(Excerpt),
    Git(Box<Page>),
    File,
    Comparison,
}

#[derive(Debug)]
pub(super) struct RoundResult {
    id: String,
    name: String,
    is_error: bool,
    body: Body,
    pub(super) text: String,
}

/// `native`: the calls came as calls. Otherwise they were written in the text, and so are results.
#[derive(Debug, Default)]
pub(super) struct RoundResults {
    native: bool,
    limit: usize,
    items: Vec<RoundResult>,
}

impl RoundResult {
    fn is_edit_call(&self) -> bool {
        matches!(
            self.name.as_str(),
            "edit_file" | "apply_patch" | "write_file" | "rename_file"
        )
    }
}

impl RoundResults {
    pub(super) fn has_edit_call(&self) -> bool {
        self.items.iter().any(RoundResult::is_edit_call)
    }

    pub(super) fn new(native: bool, limit: usize) -> Self {
        Self {
            native,
            limit,
            ..Self::default()
        }
    }

    fn prefix(&self, name: &str, is_error: bool) -> String {
        match (self.native, is_error) {
            (true, _) => String::new(),
            (false, true) => format!("tool_error {name}:\n"),
            (false, false) => format!("tool_result {name}:\n"),
        }
    }

    /// A call that did not run.
    pub(super) fn refuse(&mut self, id: String, name: &str, reason: &str) {
        self.notice(id, name, reason, true);
    }

    fn notice(&mut self, id: String, name: &str, reason: &str, is_error: bool) {
        let prefix = self.prefix(name, is_error);
        let excerpt = Excerpt::of(reason, self.limit);
        let text = excerpt.shown(self.limit.saturating_sub(prefix.chars().count()));
        self.items.push(RoundResult {
            id,
            name: name.into(),
            is_error,
            body: Body::Text(excerpt),
            text: prefix + &text,
        });
    }

    /// Bytes in memory.
    pub(super) fn held(&self) -> usize {
        let of = |item: &RoundResult| {
            let body = match &item.body {
                Body::Text(excerpt) => excerpt.held(),
                Body::Git(page) => page.held(),
                Body::File | Body::Comparison => 0,
            };
            item.text.capacity() + body
        };
        self.items.iter().map(of).sum()
    }

    pub(super) fn only_refused(
        &self,
        refused: &std::collections::BTreeMap<String, String>,
    ) -> bool {
        self.items.len() == refused.len()
            && self
                .items
                .iter()
                .all(|i| i.is_error && refused.contains_key(&i.id))
    }

    fn joined(&self) -> String {
        let texts: Vec<&str> = self.items.iter().map(|item| item.text.as_str()).collect();
        texts.join("\n\n")
    }

    pub(super) fn message(&self) -> ApiMessage {
        let block = |item: &RoundResult| ContentBlock::ToolResult {
            tool_use_id: item.id.clone(),
            content: item.text.clone(),
            is_error: item.is_error,
        };
        ApiMessage {
            role: "user".into(),
            content: match self.native {
                true => Content::Blocks(self.items.iter().map(block).collect()),
                false => Content::Text(self.joined()),
            },
            cache_hint: None,
        }
    }
}

fn message_says(message: &ApiMessage, id: &str, said: &str) -> bool {
    match &message.content {
        Content::Text(all) => {
            message.role == "user"
                && is_result_text(all)
                && all.contains(&format!("{READ_IN_TEXT}{said}"))
        }
        Content::Blocks(blocks) => blocks.iter().any(|block| match block {
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                ..
            } => cursor::id_of(tool_use_id) == id && content == said,
            _ => false,
        }),
    }
}

fn say_instead(message: &mut ApiMessage, id: &str, said: &str, text: &str) {
    match &mut message.content {
        Content::Text(all) => {
            let (old, new) = (
                format!("{READ_IN_TEXT}{said}"),
                format!("{READ_IN_TEXT}{text}"),
            );
            *all = all.replacen(&old, &new, 1);
        }
        Content::Blocks(blocks) => {
            for block in blocks {
                if let ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } = block
                    && cursor::id_of(tool_use_id) == id
                {
                    *content = text.into();
                }
            }
        }
    }
}

impl ConversationManager {
    /// Everything after a call ended, for calls that ran alone and for calls that ran together.
    pub(super) fn complete_call(
        &mut self,
        call: CompletedToolCall,
        round: &mut RoundResults,
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> Option<std::path::PathBuf> {
        let CompletedToolCall {
            id,
            name,
            input,
            mut result,
            rename_notice,
            evidence,
            page,
            compared,
            _room,
        } = call;
        let status = match result.is_err() {
            true => ToolStatus::Error,
            false => ToolStatus::Complete,
        };
        self.set_tool_call_status(&id, status, updates);
        // Publish the same page and byte cursor that the prompt receives.
        let git_page = GitTool::from_name(&name).is_some_and(|tool| {
            tool == GitTool::Output
                || result
                    .as_ref()
                    .is_ok_and(|text| text.len() > crate::runtime::json_handoff::TEXT_BYTES)
        });
        let is_part = result.is_ok() && (page.is_some() || compared.is_some() || git_page);
        if let (Some(compared), Ok(_)) = (compared, &result) {
            self.keep_comparison(&id, compared);
        }
        let stored_page = page
            .as_ref()
            .is_some_and(|page| evidence::stored_number(&page.path).is_some());
        let mut read = page
            .as_ref()
            .filter(|p| is_part && !stored_page && p.lines().is_some())
            .map(|p| p.file.clone());
        let too_small = page.as_ref().map(|page| no_room(&page.path));
        if is_part {
            let text = self.add_result(id.clone(), &name, &input, &result, page, round);
            if too_small.as_ref() == Some(&text) {
                read = None;
            }
            result = Ok(text);
        }
        if let Some(text) = &rename_notice {
            if !is_part {
                self.save_result(&id, &name, &input, text, round);
            }
            round.notice(id.clone(), &name, text, result.is_err());
        }
        let has_notice = rename_notice.is_some();
        // A part of kept output is for the model. It was shown when the call that made it ended.
        let shown = rename_notice.or_else(|| stored_page.then(|| "Read retained output.".into()));
        let block = StreamBlock::ToolResult {
            output: shown.unwrap_or_else(|| {
                evidence.as_ref().map_or_else(
                    || {
                        result
                            .as_ref()
                            .map_or_else(ToString::to_string, Clone::clone)
                    },
                    |record| record.projection(),
                )
            }),
            evidence,
            tool_call_id: id.clone(),
            is_error: result.is_err(),
        };
        self.push_tool_result_block(block, updates);
        if !is_part && !has_notice {
            self.add_result(id, &name, &input, &result, None, round);
        }
        read
    }

    /// A call that did not run has a result too, and it is numbered like one that did.
    pub(super) fn refuse_call(
        &mut self,
        round: &mut RoundResults,
        id: String,
        name: &str,
        input: &Value,
        reason: &str,
    ) {
        self.save_result(&id, name, input, reason, round);
        round.refuse(id, name, reason);
    }

    /// Gives the number under which the output is kept.
    fn save_result(
        &mut self,
        id: &str,
        name: &str,
        input: &Value,
        text: &str,
        round: &RoundResults,
    ) -> Option<u64> {
        self.results.held = self.named_results(round);
        let doc = self.task_doc.as_ref()?;
        let state = crate::runtime::TaskState::state_dir_from(self.tool_operator.working_dir());
        let saved = self
            .results
            .save(&state, &doc.info.id, id, name, input, text);
        if saved.is_err() {
            self.results.degraded = true;
            self.results.lost_output = true;
            return None;
        }
        if self.results.flush(&state, &doc.info.id).is_err() {
            self.results.degraded = true;
        }
        self.results.numbers.get(id).copied()
    }

    /// The results that the history names, or that wait to be added to it.
    fn named_results(&self, round: &RoundResults) -> HashSet<u64> {
        let number = |id: &str| self.results.numbers.get(id).copied();
        let mut named: HashSet<u64> = round.items.iter().filter_map(|i| number(&i.id)).collect();
        for item in &round.items {
            if let Body::Git(page) = &item.body {
                named.insert(page.number());
            }
        }
        for message in &self.api_messages {
            match &message.content {
                Content::Text(text) => numbers_in(text, &mut named),
                Content::Blocks(blocks) => {
                    for block in blocks {
                        match block {
                            ContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                ..
                            } => {
                                named.extend(number(tool_use_id));
                                numbers_in(content, &mut named);
                            }
                            ContentBlock::Text { text, .. } => numbers_in(text, &mut named),
                            _ => {}
                        }
                    }
                }
            }
        }
        named
    }

    /// A request is only made while all the output that it builds on is there.
    pub(super) fn all_output_kept(&self) -> Result<()> {
        anyhow::ensure!(
            !self.results.lost_output,
            "storage_degraded: Could not preserve required tool output. History is unchanged."
        );
        Ok(())
    }

    /// Gives the text without the words before it that the text protocol has.
    pub(super) fn add_result(
        &mut self,
        id: String,
        name: &str,
        input: &Value,
        result: &Result<String>,
        page: Option<Box<FilePage>>,
        round: &mut RoundResults,
    ) -> String {
        let is_error = result.is_err();
        let prefix = round.prefix(name, is_error);
        let room = round.limit.saturating_sub(prefix.chars().count());
        let source = page.as_deref().map(|page| {
            serde_json::json!({
                "path": page.path, "offset": page.lines().map(|(first, _)| first).unwrap_or(1)
            })
        });
        let tool = GitTool::from_name(name);
        let (mut body, mut text) = match (result, page) {
            (Ok(full), None) if tool == Some(GitTool::Output) => {
                let token = input["cursor"].as_str().unwrap_or_default();
                match self.read_pages.git.lookup(token, self.task_id()) {
                    Ok(pos) => {
                        let mut page = Page::new(pos, Some(token.into()), full, room);
                        let text = page.show(room);
                        (Body::Git(Box::new(page)), text)
                    }
                    Err(_) => self.excerpt(name, input, result, room),
                }
            }
            (Ok(_), Some(page)) => self.page_of_read(&id, input, *page, room),
            (Ok(_), None) if name == COMPARE => {
                let text = self.show_comparison(&id, room).unwrap_or_default();
                (Body::Comparison, text)
            }
            _ => self.excerpt(name, input, result, room),
        };
        let input = source.as_ref().unwrap_or(input);
        // A continuation is a view of its source. Keep that number for receipts without
        // allocating a new result. Refusals and execution errors still have their own records.
        let number = if let Body::Git(page) = &body {
            self.results.numbers.insert(id.clone(), page.number());
            None
        } else {
            match result {
                Ok(full) if !full.is_empty() => self.save_result(&id, name, input, full, round),
                Ok(_) => self.save_result(&id, name, input, &text, round),
                Err(error) => self.save_result(&id, name, input, &error.to_string(), round),
            }
        };
        if let (Some(number), Some(task), Ok(full), Some(_)) =
            (number, self.task_id(), result, tool)
            && tool != Some(GitTool::Output)
            && let Some(mut page) = Page::first(task, &id, number, full, room)
        {
            text = page.show(room);
            body = Body::Git(Box::new(page));
        }
        let previewed = matches!(result, Ok(full) if is_previewed(name, full));
        if let (Some(number), Body::Text(excerpt)) = (number, &mut body)
            && name != "read_file"
            && (previewed || excerpt.is_cut(room))
        {
            excerpt.follow(&format!(
                "\n[read_file path \"result:{number}\" shows the retained output]"
            ));
            text = excerpt.shown(room);
        }
        round.items.push(RoundResult {
            id,
            name: name.into(),
            is_error,
            body,
            text: prefix + &text,
        });
        text
    }

    fn excerpt(
        &mut self,
        name: &str,
        input: &Value,
        result: &Result<String>,
        room: usize,
    ) -> (Body, String) {
        let text = self.format_tool_result_for_history(name, input, result);
        let excerpt = Excerpt::of(&text, room);
        let text = excerpt.shown(room);
        (Body::Text(excerpt), text)
    }

    fn page_of_read(
        &mut self,
        id: &str,
        input: &Value,
        page: FilePage,
        room: usize,
    ) -> (Body, String) {
        let id = cursor::id_of(id);
        let note = |text: String| {
            let excerpt = Excerpt::of(&text, room);
            let text = excerpt.shown(room);
            (Body::Text(excerpt), text)
        };
        let from = input["cursor"].as_str().and_then(Cursor::parse);
        let from = from.map(|cursor| cursor.id);
        let changed = {
            let reads = self.tool_operator.reads();
            let changed = reads.changed(&page.file, &page.version);
            let Some(shown) = page.shown(&id, room, changed) else {
                return note(no_room(&page.path));
            };
            let Some((first, last)) = page.lines_until(shown.end) else {
                return note(shown.text);
            };
            // Inside a line only the cursor of this result leads on.
            let bytes = page.span(shown.end);
            if self.read_pages.known.len() < MOST_PAGES
                && shown.next != Next::Inside
                && let Some(source) = reads.covering(&page.file, &page.version, &bytes)
            {
                let (body, said) = note(format!(
                    "{NO_CHANGES}{} lines {first}-{last}. The text is in an earlier result.",
                    page.path
                ));
                let known = KnownRead {
                    id,
                    source: source.into(),
                    page,
                    room,
                    bytes,
                    said: said.clone(),
                    answered: false,
                    from,
                    task: self.task_id().cloned(),
                };
                self.read_pages.remember(known);
                return (body, said);
            }
            changed
        };
        let held = HeldPage {
            page,
            room,
            changed,
            in_prompt: true,
            reading: Reading::Closed,
            from,
            task: self.task_id().cloned(),
        };
        (Body::File, self.hold_page(id, held))
    }

    fn hold_page(&mut self, id: String, held: HeldPage) -> String {
        let room = held.room;
        if let Some(gone) = self.read_pages.insert(id.clone(), held) {
            self.tool_operator.reads().revoke(&gone);
        }
        self.show_page(&id, room).unwrap_or_default()
    }

    /// After a cut: a result may not point to a text that is gone. The model has not seen the
    /// newest results yet, so those get the text. The others say that it was removed.
    pub(super) fn follow_known_reads(&mut self) -> bool {
        let mut cleared = false;
        // Showing an unanswered page may itself evict another source. Each pass consumes one
        // reference, so the loop is bounded by MOST_PAGES even when all of them have to go.
        loop {
            let stale = {
                let reads = self.tool_operator.reads();
                self.read_pages.known.iter().position(|known| {
                    reads.covering(&known.page.file, &known.page.version, &known.bytes)
                        != Some(known.source.as_str())
                })
            };
            let Some(stale) = stale else { break };
            let known = self.read_pages.known.remove(stale);
            let id = known.id.clone();
            let says = |message: &ApiMessage| message_says(message, &id, &known.said);
            let at = match known.answered {
                true => self.api_messages.iter().position(says),
                false => self.api_messages.iter().rposition(says),
            };
            let Some(at) = at else { continue };
            cleared |= known.answered;
            self.rewrite_history(RewriteCause::BudgetPrune, at..at + 1, |this| {
                let said = known.said.clone();
                let text = match known.answered {
                    true => CLEARED.into(),
                    false => this.show_known_read(&id, known),
                };
                say_instead(&mut this.api_messages[at], &id, &said, &text);
            });
        }
        self.count_results();
        cleared
    }

    fn show_known_read(&mut self, id: &str, known: KnownRead) -> String {
        let held = HeldPage {
            page: known.page,
            room: known.room,
            changed: false,
            in_prompt: true,
            reading: Reading::Closed,
            from: known.from,
            task: known.task,
        };
        let text = self.hold_page(id.into(), held);
        let mut round = std::mem::take(&mut self.round);
        let mut items = round.items.iter_mut();
        if let Some(item) = items.find(|item| cursor::id_of(&item.id) == id) {
            let prefix = item.text.len() - known.said.len();
            item.text.replace_range(prefix.., &text);
            item.body = Body::File;
        }
        self.round = round;
        text
    }

    /// Shows a page with this much room and offers what is in it.
    fn show_page(&mut self, id: &str, room: usize) -> Option<String> {
        let held = self.read_pages.pages.get_mut(id)?;
        held.room = room;
        let Some(shown) = held.shown(id) else {
            held.reading = Reading::Closed;
            held.from = None;
            self.tool_operator.reads().revoke(id);
            return Some(no_room(&held.page.path).chars().take(room).collect());
        };
        held.reading = match (shown.next, held.page.after(shown.end)) {
            (Next::Inside, Some(start)) => Reading::Offered(shown.end, start),
            _ => Reading::Closed,
        };
        // Kept output of a tool is not a file of the workspace and gives no read of one.
        if evidence::stored_number(&held.page.path).is_none() {
            self.tool_operator.reads().offer(Delivery {
                call: id.into(),
                path: held.page.file.clone(),
                version: held.page.version.clone(),
                lines: held.page.lines()?,
                shown: held.page.span(shown.end),
            });
        }
        Some(shown.text)
    }

    /// Preview the current round against the retained source pages. Admission
    /// can remove a source, in which case its reference becomes a fresh page.
    pub(super) fn visible_rereads(&self) -> u8 {
        let mut count = self.ledger.visible_rereads;
        let reads = self.tool_operator.reads();
        for item in &self.round.items {
            match item.name.as_str() {
                _ if item.is_edit_call() => count = 0,
                "read_file" if !item.is_error => {
                    let id = cursor::id_of(&item.id);
                    if self
                        .read_pages
                        .known
                        .iter()
                        .any(|r| !r.answered && r.id == id)
                        || reads.repeats_visible_bytes(&id)
                    {
                        count = count.saturating_add(1);
                    }
                }
                _ => {}
            }
        }
        count
    }

    /// A finished read whose result is not in the history yet.
    pub(super) fn text_of_read(&self, call: &str) -> Option<String> {
        let id = cursor::id_of(call);
        let held = self.read_pages.pages.get(&id)?;
        held.in_prompt
            .then(|| held.shown(&id))?
            .map(|shown| shown.text)
    }

    /// Makes the results of the last round shorter, each for itself.
    pub(super) fn shorten_results_in(&mut self, message: &mut ApiMessage, chars: usize) {
        let mut round = std::mem::take(&mut self.round);
        let known = match &message.content {
            Content::Blocks(_) => round.native,
            Content::Text(text) => !round.native && *text == round.joined(),
        };
        if known {
            for at in 0..round.items.len() {
                if round.items[at].text.chars().count() <= chars {
                    continue;
                }
                let prefix = round.prefix(&round.items[at].name, round.items[at].is_error);
                let item = &mut round.items[at];
                let room = chars.saturating_sub(prefix.chars().count());
                let text = match &mut item.body {
                    Body::Git(page) => page.show(room),
                    Body::Text(excerpt) => excerpt.shown(room),
                    Body::Comparison => self.show_comparison(&item.id, room).unwrap_or_default(),
                    Body::File => self
                        .show_page(&cursor::id_of(&item.id), room)
                        .unwrap_or_default(),
                };
                item.text = prefix + &text;
            }
        }
        match &mut message.content {
            Content::Text(text) if known => *text = round.joined(),
            Content::Text(text) => *text = Excerpt::of(text, chars).shown(chars),
            Content::Blocks(blocks) => {
                for block in blocks {
                    let ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        ..
                    } = block
                    else {
                        continue;
                    };
                    let id = cursor::id_of(tool_use_id);
                    let held = self.read_pages.pages.get(&id);
                    let held = held.is_some_and(|held| held.in_prompt);
                    if let Some(item) = round.items.iter().find(|item| item.id == *tool_use_id) {
                        content.clone_from(&item.text);
                    } else if content.chars().count() <= chars {
                    } else if held {
                        *content = self.show_page(&id, chars).unwrap_or_default();
                    } else if self.comparisons.has(tool_use_id) {
                        let page = self.show_comparison(tool_use_id, chars);
                        *content = page.unwrap_or_default();
                    } else {
                        *content = Excerpt::of(content, chars).shown(chars);
                    }
                }
            }
        }
        self.round = round;
    }

    /// After every change of the history: a part that is not in the prompt as it was shown is no
    /// reason for an edit any more, and its text is let go.
    pub(super) fn follow_history(&mut self) {
        let messages = &self.api_messages;
        self.prompt_log.result_lists.retain(|id, _| {
            messages.iter().any(|message| {
                let Content::Blocks(blocks) = &message.content else { return false };
                blocks.iter().any(|block| {
                    matches!(block, ContentBlock::ToolResult { tool_use_id, .. } if tool_use_id == id)
                })
            })
        });
        self.comparisons.follow(messages);
        self.read_pages.known.retain(|read| {
            messages
                .iter()
                .any(|message| message_says(message, &read.id, &read.said))
        });
        if self.read_pages.known.is_empty() {
            self.read_pages.known = Vec::new();
        }
        for (id, held) in &mut self.read_pages.pages {
            if !held.in_prompt {
                continue;
            }
            if let Some(shown) = held.shown(id)
                && messages
                    .iter()
                    .any(|message| message_says(message, id, &shown.text))
            {
                continue;
            }
            self.tool_operator.reads().revoke(id);
            held.in_prompt = false;
            held.page.let_text_go();
            // The model never learned this cursor.
            if matches!(held.reading, Reading::Offered(..)) {
                held.reading = Reading::Closed;
            }
        }
        self.count_results();
    }

    /// The model has answered a request with all that was offered, and the answer is good. Called
    /// before anything that the answer asks for.
    pub(super) fn accept_results(&mut self) {
        if self.cancel.is_cancelled() {
            return;
        }
        for item in &mut self.round.items {
            if let Body::Git(page) = &mut item.body
                && page.delivered
                && self
                    .api_messages
                    .iter()
                    .any(|message| match &message.content {
                        Content::Text(text) => message.role == "user" && text.contains(&item.text),
                        Content::Blocks(blocks) => blocks.iter().any(|block| {
                            matches!(block,
                        ContentBlock::ToolResult { tool_use_id, content, .. }
                        if tool_use_id == &item.id && content == &item.text)
                        }),
                    })
            {
                self.read_pages.git.accept(page);
                page.delivered = false;
            }
        }
        self.tool_operator.reads().accept();
        self.comparisons.accept();
        let mut used = Vec::new();
        for known in &mut self.read_pages.known {
            known.answered = true;
            known.page.let_text_go();
            used.extend(known.from.take());
        }
        for held in self.read_pages.pages.values_mut() {
            held.reading = match std::mem::replace(&mut held.reading, Reading::Closed) {
                Reading::Offered(at, start) => Reading::Open(at, start),
                other => other,
            };
            // A part that never arrived did not use its cursor.
            if held.in_prompt {
                used.extend(held.from.take());
            }
        }
        for id in used {
            if let Some(held) = self.read_pages.pages.get_mut(&id)
                && let Reading::Open(at, _) = held.reading
            {
                held.reading = Reading::Used(at);
            }
        }
        self.count_results();
    }

    pub(super) fn forget_pages(&mut self) {
        self.read_pages = HeldPages::default();
        self.comparisons = Comparisons::default();
        self.round = RoundResults::default();
        self.tool_operator.forget_reads();
        self.count_results();
    }

    /// The file and the place that a call of `read_file` means. Only memory is looked at.
    /// A call for the kept output of a result, by its path or by a cursor of such a part.
    pub(super) fn asks_for_stored(&self, input: &Value) -> bool {
        let path = input["path"].as_str().or_else(|| {
            let cursor = Cursor::parse(input["cursor"].as_str()?)?;
            Some(&self.read_pages.pages.get(&cursor.id)?.page.path)
        });
        path.and_then(evidence::stored_number).is_some()
    }

    pub(super) fn start_of_read(&self, input: &Value, most: usize) -> Result<(String, Start)> {
        let number = |name: &str| {
            let number = input[name].as_u64();
            number.and_then(|number| usize::try_from(number).ok())
        };
        let Some(text) = input["cursor"].as_str() else {
            let path = input["path"].as_str().unwrap_or_default();
            let first = number("offset").unwrap_or(1).max(1);
            let most = number("limit").unwrap_or(most).min(most);
            return Ok((path.into(), Start::Line { first, most }));
        };
        let cursor = Cursor::parse(text).ok_or_else(|| anyhow!("cursor_malformed: {text}"))?;
        let task = self.task_id();
        let again = "Read the file with its path and an offset.";
        let Some(held) = self.read_pages.pages.get(&cursor.id) else {
            if self.was_read(&cursor.id) {
                bail!("cursor_expired: {cursor}. {again}")
            }
            bail!("cursor_unknown: {cursor}. {again}")
        };
        if held.task.as_ref() != task {
            bail!("cursor_unknown: {cursor}. {again}");
        }
        match &held.reading {
            Reading::Open(at, start) if *at == cursor.at => {
                Ok((held.page.path.clone(), start.clone()))
            }
            Reading::Used(at) if *at == cursor.at => bail!(
                "cursor_replayed: the part after {cursor} was already returned. Read on where that part ends."
            ),
            _ => bail!("cursor_not_issued: no result ended at {cursor}. {again}"),
        }
    }

    fn entries(&self) -> impl Iterator<Item = &PulseEntry> {
        self.task_doc.iter().flat_map(|doc| {
            doc.active_pulse
                .iter()
                .map(|pulse| &pulse.entries)
                .chain(doc.completed_turns.iter().map(|pulse| &pulse.entries))
                .flatten()
        })
    }

    pub(super) fn recorded_results(&self) -> usize {
        let size = |entry: &PulseEntry| match entry {
            PulseEntry::ToolResult { output, .. } => output.capacity(),
            _ => 0,
        };
        self.entries().map(size).sum()
    }

    /// The kind of the tool whose successful result has this name.
    fn was_read(&self, id: &str) -> bool {
        self.entries().any(|entry| match entry {
            PulseEntry::ToolResult {
                tool_call_id,
                tool_name: Some(name),
                is_error: false,
                ..
            } => cursor::id_of(tool_call_id) == id && name == "read_file",
            _ => false,
        })
    }
}

fn no_room(path: &str) -> String {
    format!("page_too_small: there was no room for any of {path}. Ask for it alone.")
}

/// The numbers in `path "result:N"`, as a shortened result writes it.
fn numbers_in(text: &str, named: &mut HashSet<u64>) {
    for part in text.split("path \"result:").skip(1) {
        let digits = part.split(|c: char| !c.is_ascii_digit()).next();
        named.extend(digits.and_then(|digits| digits.parse::<u64>().ok()));
    }
}

/// Compares results of `read_file`. The name in a cursor is another one for every call.
pub(super) fn without_cursor(output: &str) -> (&str, &str) {
    let (head, text) = output.split_once('\n').unwrap_or((output, ""));
    (head.split(", next cursor ").next().unwrap_or(head), text)
}
