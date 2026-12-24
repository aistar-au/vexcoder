#[derive(Debug, Clone, PartialEq)]
pub enum NormalisedChunk {
    Text(String),
    TaggedToolCall {
        name: String,
        input: serde_json::Value,
        /// Written as JSON, so every value has a type. Values between tags are only text.
        typed: bool,
    },
}

const TOOL_CALL: &str = "<tool_call>";
const TOOL_CALL_END: &str = "</tool_call>";
const FUNCTION: &str = "<function=";
const FUNCTION_END: &str = "</function>";
const PARAMETER: &str = "<parameter=";
const PARAMETER_END: &str = "</parameter>";

/// Finds calls that a model wrote as text. Marks inside code blocks and inline code are
/// examples: they stay text.
#[derive(Default)]
pub struct StreamTextNormaliser {
    pending: String,
    code: CodeMarks,
}

/// Name, arguments, and whether the arguments were JSON.
type WrittenCall = (String, serde_json::Value, bool);

enum Mark {
    /// More text can still change the meaning.
    Wait,
    /// Ordinary text.
    None,
    /// A wrapper of this length without a meaning of its own.
    Skip(usize),
    Call(usize, Option<WrittenCall>),
}

impl StreamTextNormaliser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn normalise(&mut self, text: &str) -> Vec<NormalisedChunk> {
        self.pending.push_str(text);
        self.read(false)
    }

    pub fn finish(&mut self) -> Vec<NormalisedChunk> {
        self.read(true)
    }

    fn read(&mut self, ended: bool) -> Vec<NormalisedChunk> {
        let pending = std::mem::take(&mut self.pending);
        let mut chunks = Vec::new();
        let mut text = String::new();
        let mut at = 0;
        while let Some(next) = pending[at..].chars().next() {
            let rest = &pending[at..];
            let mark = if next == '<' && !self.code.is_open() {
                read_mark(rest, ended)
            } else {
                Mark::None
            };
            match mark {
                Mark::Wait => {
                    self.pending = rest.to_string();
                    break;
                }
                Mark::None => {
                    self.code.step(next);
                    text.push(next);
                    at += next.len_utf8();
                }
                Mark::Skip(length) => at += length,
                Mark::Call(length, Some((name, input, typed))) => {
                    push_text_chunk(&mut chunks, std::mem::take(&mut text));
                    chunks.push(NormalisedChunk::TaggedToolCall { name, input, typed });
                    at += length;
                }
                // Not readable. Shown, so that it does not vanish.
                Mark::Call(length, None) => {
                    text.push_str(&rest[..length]);
                    at += length;
                }
            }
        }
        push_text_chunk(&mut chunks, text);
        chunks
    }
}

fn push_text_chunk(chunks: &mut Vec<NormalisedChunk>, text: String) {
    if !text.is_empty() {
        chunks.push(NormalisedChunk::Text(text));
    }
}

fn read_mark(rest: &str, ended: bool) -> Mark {
    if rest.starts_with(TOOL_CALL_END) {
        return Mark::Skip(TOOL_CALL_END.len());
    }
    if let Some(body) = rest.strip_prefix(TOOL_CALL) {
        let inner = body.trim_start();
        if !inner.starts_with('{') {
            return if inner.is_empty() && !ended {
                Mark::Wait
            } else {
                Mark::Skip(TOOL_CALL.len())
            };
        }
        return match body.find(TOOL_CALL_END) {
            Some(end) => Mark::Call(
                TOOL_CALL.len() + end + TOOL_CALL_END.len(),
                parse_hermes_json_tool_call(body[..end].trim()),
            ),
            None if ended => Mark::Call(rest.len(), None),
            None => Mark::Wait,
        };
    }
    if rest.starts_with(FUNCTION) {
        return match function_end(rest) {
            Some(end) => Mark::Call(end, parse_single_tagged_tool_call(&rest[..end])),
            None if ended => Mark::Call(rest.len(), None),
            None => Mark::Wait,
        };
    }
    let may_become_a_mark = [TOOL_CALL, TOOL_CALL_END, FUNCTION]
        .iter()
        .any(|mark| mark.starts_with(rest));
    if may_become_a_mark && !ended {
        Mark::Wait
    } else {
        Mark::None
    }
}

/// The first `</function>` that is not part of a value.
fn function_end(function: &str) -> Option<usize> {
    let mut at = 0;
    loop {
        let end = at + function[at..].find(FUNCTION_END)?;
        match function[at..end].find(PARAMETER) {
            Some(open) => {
                let value = at + open + PARAMETER.len();
                at = value + function[value..].find(PARAMETER_END)? + PARAMETER_END.len();
            }
            None => return Some(end + FUNCTION_END.len()),
        }
    }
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

fn parse_hermes_json_tool_call(content: &str) -> Option<WrittenCall> {
    let call = serde_json::from_str::<serde_json::Value>(content).ok()?;
    let name = call.get("name")?.as_str()?.trim().to_string();
    let input = match call.get("arguments").or_else(|| call.get("parameters")) {
        Some(serde_json::Value::String(text)) => serde_json::from_str(text).ok()?,
        Some(value) => value.clone(),
        None => serde_json::Value::Object(serde_json::Map::new()),
    };
    (!name.is_empty() && input.is_object()).then_some((name, input, true))
}

fn tag_name(raw: &str) -> String {
    raw.trim().trim_matches('"').trim_matches('\'').to_string()
}

fn parse_single_tagged_tool_call(raw: &str) -> Option<WrittenCall> {
    let (name, body) = raw[FUNCTION.len()..raw.len() - FUNCTION_END.len()].split_once('>')?;
    let name = tag_name(name);
    if name.is_empty() {
        return None;
    }
    let params = parse_tagged_parameters(body)?;
    if params.is_empty() && body.trim_start().starts_with('{') {
        let input: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
        return Some((name, input, true));
    }
    Some((name, serde_json::Value::Object(params), false))
}

/// Values stay the text that the model wrote. The tool's schema decides their type later.
fn parse_tagged_parameters(mut body: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    let mut input = serde_json::Map::new();
    while let Some((_, rest)) = body.split_once(PARAMETER) {
        let (key, rest) = rest.split_once('>')?;
        let (value, rest) = rest.split_once(PARAMETER_END)?;
        let key = tag_name(key);
        if key.is_empty() || input.contains_key(&key) {
            return None;
        }
        input.insert(key, without_template_breaks(value).into());
        body = rest;
    }
    Some(input)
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
mod tests {
    use super::{NormalisedChunk, StreamTextNormaliser};
    use serde_json::json;

    #[test]
    fn normalise_splits_text_and_tagged_tool_call() {
        let mut normaliser = StreamTextNormaliser::new();
        let chunks = normaliser.normalise(
            "Let me inspect that.\n<function=read_file>\n<parameter=path>file.txt</parameter>\n<parameter=offset>3</parameter>\n</function>\nAfter the read.",
        );

        assert_eq!(
            chunks,
            vec![
                NormalisedChunk::Text("Let me inspect that.\n".to_string()),
                NormalisedChunk::TaggedToolCall {
                    name: "read_file".to_string(),
                    input: json!({"path": "file.txt", "offset": "3"}),
                    typed: false,
                },
                NormalisedChunk::Text("\nAfter the read.".to_string()),
            ]
        );
    }

    #[test]
    fn normalise_buffers_incomplete_function_until_closed() {
        let mut normaliser = StreamTextNormaliser::new();
        let first = normaliser.normalise("preface\n<function=read_file>\n<parameter=path>");
        assert_eq!(first, vec![NormalisedChunk::Text("preface\n".to_string())]);

        let second = normaliser.normalise("file.txt</parameter>\n</function>");
        assert_eq!(
            second,
            vec![NormalisedChunk::TaggedToolCall {
                name: "read_file".to_string(),
                input: json!({"path": "file.txt"}),
                typed: false,
            }]
        );
    }

    #[test]
    fn normalise_qwen3_coder_tool_call_with_outer_wrapper() {
        let mut normaliser = StreamTextNormaliser::new();
        let chunks = normaliser.normalise(
            "<tool_call>\n<function=read_file>\n<parameter=path>src/lib.rs</parameter>\n</function>\n</tool_call>",
        );
        assert_eq!(
            chunks,
            vec![
                NormalisedChunk::Text("\n".to_string()),
                NormalisedChunk::TaggedToolCall {
                    name: "read_file".to_string(),
                    input: json!({"path": "src/lib.rs"}),
                    typed: false,
                },
                NormalisedChunk::Text("\n".to_string()),
            ]
        );
    }

    #[test]
    fn normalise_hermes_json_tool_call() {
        let mut normaliser = StreamTextNormaliser::new();
        let chunks = normaliser.normalise(
            "Let me read it.\n<tool_call>\n{\"name\": \"read_file\", \"arguments\": {\"path\": \"Cargo.toml\"}}\n</tool_call>",
        );
        assert_eq!(
            chunks,
            vec![
                NormalisedChunk::Text("Let me read it.\n".to_string()),
                NormalisedChunk::TaggedToolCall {
                    name: "read_file".to_string(),
                    input: json!({"path": "Cargo.toml"}),
                    typed: true,
                },
            ]
        );
    }

    #[test]
    fn normalise_hermes_json_tool_call_string_arguments() {
        let mut normaliser = StreamTextNormaliser::new();
        let chunks = normaliser.normalise(
            "<tool_call>{\"name\": \"search_files\", \"arguments\": \"{\\\"pattern\\\": \\\"*.rs\\\"}\"}</tool_call>",
        );
        assert_eq!(
            chunks,
            vec![NormalisedChunk::TaggedToolCall {
                name: "search_files".to_string(),
                input: json!({"pattern": "*.rs"}),
                typed: true,
            }]
        );
    }

    #[test]
    fn normalise_buffers_incomplete_hermes_tool_call() {
        let mut normaliser = StreamTextNormaliser::new();
        let first = normaliser
            .normalise("<tool_call>\n{\"name\": \"read_file\", \"arguments\": {\"path\":");
        assert_eq!(first, vec![]);

        let second = normaliser.normalise(" \"README.md\"}}\n</tool_call>");
        assert_eq!(
            second,
            vec![NormalisedChunk::TaggedToolCall {
                name: "read_file".to_string(),
                input: json!({"path": "README.md"}),
                typed: true,
            }]
        );
    }

    #[test]
    fn normalise_function_with_json_body_fallback() {
        let mut normaliser = StreamTextNormaliser::new();
        let chunks =
            normaliser.normalise("<function=read_file>\n{\"path\": \"src/main.rs\"}\n</function>");
        assert_eq!(
            chunks,
            vec![NormalisedChunk::TaggedToolCall {
                name: "read_file".to_string(),
                input: json!({"path": "src/main.rs"}),
                typed: true,
            }]
        );
    }

    /// Every way of splitting must give the same calls and the same text.
    fn read_all(text: &str) -> (Vec<(String, serde_json::Value)>, String) {
        let whole = read_parts([text]);
        for at in (1..text.len()).filter(|at| text.is_char_boundary(*at)) {
            assert_eq!(
                read_parts([&text[..at], &text[at..]]),
                whole,
                "split at {at}"
            );
        }
        let single: Vec<String> = text.chars().map(String::from).collect();
        assert_eq!(read_parts(single.iter().map(String::as_str)), whole);
        whole
    }

    fn read_parts<'a>(
        parts: impl IntoIterator<Item = &'a str>,
    ) -> (Vec<(String, serde_json::Value)>, String) {
        let mut normaliser = StreamTextNormaliser::new();
        let mut chunks: Vec<_> = parts
            .into_iter()
            .flat_map(|part| normaliser.normalise(part))
            .collect();
        chunks.extend(normaliser.finish());
        let (mut calls, mut text) = (Vec::new(), String::new());
        for chunk in chunks {
            match chunk {
                NormalisedChunk::Text(part) => text.push_str(&part),
                NormalisedChunk::TaggedToolCall { name, input, .. } => calls.push((name, input)),
            }
        }
        (calls, text)
    }

    const XML: &str = "<function=f><parameter=a>1</parameter></function>";

    #[test]
    fn plan_05_examples_in_code_stay_text() {
        for text in [
            format!("```\n{XML}\n```\n"),
            format!("```xml\n{XML}\n```"),
            format!("~~~\n```\n{XML}\n~~~\n"),
            format!("- list\n  ```\n  {XML}\n  ```\n"),
            format!("> ```\n> {XML}\n"),
            format!("Use `{XML}` here"),
            format!("Use ``{XML}`` here"),
            "`<tool_call>` opens a call, a < b".to_string(),
            "```\n<tool_call>{\"name\":\"f\",\"arguments\":{}}</tool_call>\n```".to_string(),
        ] {
            assert_eq!(read_all(&text), (vec![], text.clone()));
        }
    }

    #[test]
    fn plan_05_calls_after_code_still_run() {
        for before in [
            "```\nx\n```\n",
            "a `b` c ",
            "```a``` ",
            "it`s\n",
            "~/x ",
            "5 ` 3\n",
        ] {
            let (calls, text) = read_all(&format!("{before}{XML}"));
            assert_eq!(
                calls,
                vec![("f".to_string(), json!({ "a": "1" }))],
                "{before:?}"
            );
            assert_eq!(text, before);
        }
    }

    #[test]
    fn plan_05_values_keep_their_text() {
        for value in [
            "",
            " a ",
            "\n\n",
            "00123",
            "false",
            "null",
            "[\"a\"]",
            "a\r\nb",
            "&lt;b&gt;",
            "é漢",
            "</function>",
            "<parameter=x>",
            "```\n<function=g></function>\n```",
            "\"q\"",
        ] {
            let text = format!(
                "<tool_call>\n<function=f>\n<parameter=a>\n{value}\n</parameter>\n</function>\n</tool_call>"
            );
            let (calls, _) = read_all(&text);
            assert_eq!(
                calls,
                vec![("f".to_string(), json!({ "a": value }))],
                "{value:?}"
            );
        }
    }

    #[test]
    fn plan_05_json_calls_in_any_pieces() {
        let ok = [
            "<tool_call>\n{\"name\":\"f\",\"arguments\":{\"a\":1}}\n</tool_call>",
            "<tool_call>{\"name\":\"f\",\"parameters\":{\"a\":1}}</tool_call>",
        ];
        for text in ok {
            assert_eq!(read_all(text).0, vec![("f".to_string(), json!({ "a": 1 }))]);
        }
        for text in [
            "<tool_call>{\"name\":\"f\",\"arguments\":{</tool_call>",
            "<tool_call>{\"name\":\"f\",\"arguments\":\"no\"}</tool_call>",
            "<tool_call>{\"name\":\"f\"",
            "<function=f><parameter=a>1",
            "<function=f><parameter=a>1</parameter><parameter=a>2</parameter></function>",
        ] {
            assert_eq!(read_all(text), (vec![], text.to_string()), "shown, not run");
        }
    }
}
