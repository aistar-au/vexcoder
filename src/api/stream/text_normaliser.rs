use super::strict_json;
use serde_json::{Map, Value};

pub(crate) const MAX_ARGUMENT_BYTES: usize = 1 << 20;
// Allow escaped JSON and markup independently of the compact argument budget.
const MAX_WRITTEN_BYTES: usize = 8 * MAX_ARGUMENT_BYTES;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum ArgumentSource {
    Json,
    TaggedText,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NormalisedChunk {
    Text(String),
    Reasoning,
    BrokenCall,
    TooLarge,
    TaggedToolCall {
        name: String,
        input: Value,
        source: ArgumentSource,
        text: String,
    },
}

const TOOL_CALL: &str = "<tool_call>";
const TOOL_CALL_END: &str = "</tool_call>";
const FUNCTION: &str = "<function=";
const FUNCTION_END: &str = "</function>";
const PARAMETER: &str = "<parameter=";
const PARAMETER_END: &str = "</parameter>";

/// A template may omit the opening reasoning tag. Until the block closes even
/// apparently visible text and complete calls can belong to a private prefix.
#[derive(Default)]
pub struct StreamTextNormaliser {
    pending: String,
    overflow: bool,
}

impl StreamTextNormaliser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn normalise(&mut self, text: &str) -> Vec<NormalisedChunk> {
        if !self.overflow {
            if text.len() > MAX_WRITTEN_BYTES - self.pending.len() {
                self.overflow = true;
                self.pending.clear();
            } else {
                self.pending.push_str(text);
            }
        }
        Vec::new()
    }

    pub fn finish(&mut self) -> Vec<NormalisedChunk> {
        if std::mem::take(&mut self.overflow) {
            return vec![NormalisedChunk::TooLarge];
        }
        read_block(&std::mem::take(&mut self.pending))
    }
}

fn read_block(block: &str) -> Vec<NormalisedChunk> {
    // Classify the prefix before interpreting markup inside it.
    let mut code = CodeMarks::default();
    let mut chunks = Vec::new();
    let mut rest = block;
    if block.contains("</think>") {
        for (at, ch) in block.char_indices() {
            if ch == '<'
                && !code.is_open()
                && let Some(after) = block[at..].strip_prefix("</think>")
            {
                rest = after;
                chunks.push(NormalisedChunk::Reasoning);
                break;
            }
            code.step(ch);
        }
    }
    if chunks.is_empty() && block.trim_start().starts_with("<think>") {
        return vec![NormalisedChunk::Reasoning];
    }
    let mut code = CodeMarks::default();
    let mut text_start = rest;
    while let Some(ch) = rest.chars().next() {
        if ch == '<' && !code.is_open() && is_mark(rest) {
            let text = &text_start[..text_start.len() - rest.len()];
            if !text.is_empty() {
                chunks.push(NormalisedChunk::Text(text.into()));
            }
            match read_mark(rest) {
                Some((calls, after)) => {
                    chunks.extend(calls);
                    rest = after;
                    text_start = rest;
                    continue;
                }
                None => return vec![NormalisedChunk::BrokenCall],
            }
        }

        code.step(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !text_start.is_empty() {
        chunks.push(NormalisedChunk::Text(text_start.into()));
    }
    chunks
}

fn is_mark(text: &str) -> bool {
    [
        TOOL_CALL,
        TOOL_CALL_END,
        FUNCTION,
        FUNCTION_END,
        PARAMETER,
        PARAMETER_END,
    ]
    .iter()
    .any(|tag| text.starts_with(tag) || (text.len() >= 3 && tag.starts_with(text)))
}

/// A wrapper is an atomic group. Keep its original bytes exactly once even if
/// it contains more than one function.
fn read_mark(text: &str) -> Option<(Vec<NormalisedChunk>, &str)> {
    let wrapped = text.starts_with(TOOL_CALL);
    let mut body = text.strip_prefix(TOOL_CALL).unwrap_or(text).trim_start();
    let mut calls = Vec::new();
    let mut start = text;
    loop {
        let (name, input, source, tail) = if wrapped && calls.is_empty() && body.starts_with('{') {
            let (json, after) = json_before(body, TOOL_CALL_END)?;
            let mut call = strict_json::parse(json).ok()?;
            let fields = call.as_object_mut()?;
            let name = fields.remove("name")?.as_str()?.to_owned();
            if name.trim().is_empty() || fields.len() != 1 {
                return None;
            }
            let input = fields
                .remove("arguments")
                .or_else(|| fields.remove("parameters"))?;
            let input = match input {
                Value::String(encoded) => strict_json::parse(&encoded).ok()?,
                value => value,
            };
            (name, input, ArgumentSource::Json, after)
        } else {
            read_function(body)?
        };
        if !input.is_object() {
            return None;
        }
        if serde_json::to_vec(&input).ok()?.len() > MAX_ARGUMENT_BYTES {
            return Some((vec![NormalisedChunk::TooLarge], ""));
        }
        let more = wrapped && tail.trim_start().starts_with(FUNCTION);
        let after = if wrapped && !more {
            tail.trim_start().strip_prefix(TOOL_CALL_END)?
        } else {
            tail
        };
        calls.push(NormalisedChunk::TaggedToolCall {
            name,
            input,
            source,
            text: start[..start.len() - after.len()].to_owned(),
        });
        if !more {
            return Some((calls, after));
        }
        start = after;
        body = after.trim_start();
    }
}

/// Return the JSON and the tail starting at the delimiter. Only delimiters
/// outside JSON strings can end a body. Strict JSON decoding happens once.
fn json_before<'a>(body: &'a str, delimiter: &str) -> Option<(&'a str, &'a str)> {
    let (mut quoted, mut escaped) = (false, false);
    for (index, byte) in body.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b'<' if !quoted && body[index..].starts_with(delimiter) => {
                return Some(body.split_at(index));
            }
            _ => {}
        }
    }
    None
}

fn named_tag<'a>(body: &'a str, prefix: &str) -> Option<(&'a str, &'a str)> {
    let (raw, tail) = body.strip_prefix(prefix)?.split_once('>')?;
    let name = raw.trim();
    let name = match name.chars().next()? {
        quote @ ('"' | '\'') => name.strip_prefix(quote)?.strip_suffix(quote)?,
        _ => name,
    };
    (!name.is_empty() && !name.contains(['<', '"', '\''])).then_some((name, tail))
}

fn read_function(body: &str) -> Option<(String, Value, ArgumentSource, &str)> {
    let (name, tail) = named_tag(body, FUNCTION)?;
    let mut body = tail.trim_start();
    let (input, source) = if body.starts_with('{') {
        let (json, tail) = json_before(body, FUNCTION_END)?;
        body = tail;
        (strict_json::parse(json).ok()?, ArgumentSource::Json)
    } else {
        let mut fields = Map::new();
        while body.starts_with(PARAMETER) {
            let (key, tail) = named_tag(body, PARAMETER)?;
            let (value, tail) = tail.split_once(PARAMETER_END)?;
            if fields.contains_key(key) {
                return None;
            }
            fields.insert(key.to_owned(), without_template_breaks(value).into());
            body = tail.trim_start();
        }
        (Value::Object(fields), ArgumentSource::TaggedText)
    };
    Some((
        name.to_owned(),
        input,
        source,
        body.strip_prefix(FUNCTION_END)?,
    ))
}
/// Markdown code around the current place.
#[derive(Clone, Default)]
struct CodeMarks {
    /// Character and length of the fence of an open block.
    block: Option<(char, usize)>,
    /// Length of the marks around open inline code. It ends with the line.
    inline: usize,
    /// Marks read so far: character, count, and whether they lead their line.
    run: Option<(char, usize, bool)>,
    /// Only spaces and list or quote signs so far.
    line_has_text: bool,
    /// The line holds a fence that closes the block if nothing follows.
    closing: bool,
    /// Inside the line that opened the block.
    opening: bool,
}

impl CodeMarks {
    fn is_open(&self) -> bool {
        let mut now = self.clone();
        now.end_run();
        now.block.is_some() || now.inline > 0
    }

    fn step(&mut self, next: char) {
        match &mut self.run {
            Some((mark, count, _)) if *mark == next => {
                *count += 1;
                return;
            }
            Some(_) => self.end_run(),
            None => {}
        }
        match next {
            '\n' => {
                if self.closing {
                    self.block = None;
                }
                (self.closing, self.opening) = (false, false);
                self.line_has_text = false;
                self.inline = 0;
            }
            '`' | '~' => {
                self.run = Some((next, 1, !self.line_has_text));
                self.line_has_text = true;
                self.closing = false;
            }
            '>' | '-' | '*' | '+' | '.' | ')' | '0'..='9' if !self.closing => {}
            _ if next.is_whitespace() => {}
            _ => (self.line_has_text, self.closing) = (true, false),
        }
    }

    fn end_run(&mut self) {
        let Some((mark, count, leads)) = self.run.take() else {
            return;
        };
        match self.block {
            // Marks later in the opening line: it was inline code after all.
            Some(_) if self.opening && mark == '`' => (self.block, self.opening) = (None, false),
            Some((open, length)) => self.closing = leads && mark == open && count >= length,
            None if leads && count >= 3 => {
                (self.block, self.opening) = (Some((mark, count)), true);
            }
            None if mark == '`' && self.inline == 0 => self.inline = count,
            None if mark == '`' && self.inline == count => self.inline = 0,
            None => {}
        }
    }
}

/// The template puts one line break after the opening tag and one before the closing tag.
fn without_template_breaks(value: &str) -> &str {
    let value = value
        .strip_prefix("\r\n")
        .or_else(|| value.strip_prefix('\n'))
        .unwrap_or(value);
    value
        .strip_suffix("\r\n")
        .or_else(|| value.strip_suffix('\n'))
        .unwrap_or(value)
}

#[cfg(test)]
mod tests;
