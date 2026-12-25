//! A second reader of model answers. It follows the SSE standard and the two public protocols and
//! shares no code with the program, so a mistake in one of them shows as a difference.
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Call {
    pub name: String,
    pub text: String,
}

impl Call {
    /// The arguments. None: the text is not one object.
    pub fn input(&self) -> Option<Value> {
        match self.text.is_empty() {
            true => Some(Value::Object(Map::new())),
            false => serde_json::from_str(&self.text)
                .ok()
                .filter(Value::is_object),
        }
    }
}

#[derive(Default)]
pub struct Answer {
    pub text: Vec<String>,
    pub calls: Vec<Call>,
    /// `call`, `end` or `limit`, whatever the protocol calls it.
    pub ended: Option<&'static str>,
    pub closed: bool,
    /// Tokens of the whole prompt, those of them that came from the cache, and tokens written.
    pub tokens: Option<(u64, u64, u64)>,
}

/// The data of every event of a stream.
pub fn data(raw: &str) -> Vec<String> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (mut events, mut lines) = (Vec::new(), Vec::new());
    for line in text.split('\n') {
        if line.is_empty() {
            if !lines.is_empty() {
                events.push(lines.join("\n"));
            }
            lines.clear();
        } else if let Some(value) = line.strip_prefix("data:") {
            lines.push(value.strip_prefix(' ').unwrap_or(value).to_string());
        }
    }
    events
}

pub fn read(raw: &str) -> Answer {
    let mut answer = Answer::default();
    let mut places: BTreeMap<u64, usize> = BTreeMap::new();
    let mut usage = Map::new();
    for event in data(raw) {
        if event == "[DONE]" {
            answer.closed = true;
            continue;
        }
        let item: Value = serde_json::from_str(&event).expect("an event is JSON");
        if let Some(kind) = item["type"].as_str() {
            messages(&mut answer, &mut places, kind, &item);
        } else {
            chat(&mut answer, &mut places, &item);
        }
        for source in [&item["usage"], &item["message"]["usage"]] {
            usage.extend(source.as_object().cloned().unwrap_or_default());
        }
    }
    let count = |name: &str| usage.get(name).and_then(Value::as_u64);
    let sum = |names: &[&str]| names.iter().filter_map(|name| count(name)).sum::<u64>();
    answer.tokens = (!usage.is_empty()).then(|| match count("prompt_tokens") {
        // Chat counts the cached tokens as a part of the prompt.
        Some(prompt) => {
            let cached = usage
                .get("prompt_tokens_details")
                .and_then(|part| part["cached_tokens"].as_u64());
            (
                prompt,
                cached.unwrap_or_default(),
                sum(&["completion_tokens"]),
            )
        }
        // Messages counts them beside it.
        None => (
            sum(&[
                "input_tokens",
                "cache_read_input_tokens",
                "cache_creation_input_tokens",
            ]),
            sum(&["cache_read_input_tokens"]),
            sum(&["output_tokens"]),
        ),
    });
    answer
}

fn messages(answer: &mut Answer, places: &mut BTreeMap<u64, usize>, kind: &str, item: &Value) {
    let index = item["index"].as_u64().unwrap_or_default();
    match kind {
        "content_block_start" if item["content_block"]["type"] == "tool_use" => {
            places.insert(index, answer.calls.len());
            answer.calls.push(Call {
                name: string(&item["content_block"]["name"]),
                text: String::new(),
            });
        }
        "content_block_delta" => match item["delta"]["partial_json"].as_str() {
            Some(piece) => answer.calls[places[&index]].text.push_str(piece),
            None => {
                let text = item["delta"]["text"]
                    .as_str()
                    .or(item["delta"]["thinking"].as_str());
                answer
                    .text
                    .extend(text.filter(|text| !text.is_empty()).map(str::to_string));
            }
        },
        "message_delta" => answer.ended = reason(&item["delta"]["stop_reason"]).or(answer.ended),
        "message_stop" => answer.closed = true,
        _ => {}
    }
}

fn chat(answer: &mut Answer, places: &mut BTreeMap<u64, usize>, item: &Value) {
    for choice in item["choices"].as_array().into_iter().flatten() {
        let delta = &choice["delta"];
        for field in ["content", "reasoning_content"] {
            let text = delta[field].as_str().filter(|text| !text.is_empty());
            answer.text.extend(text.map(str::to_string));
        }
        for part in delta["tool_calls"].as_array().into_iter().flatten() {
            let place = *places
                .entry(part["index"].as_u64().unwrap())
                .or_insert_with(|| {
                    answer.calls.push(Call::default());
                    answer.calls.len() - 1
                });
            let call = &mut answer.calls[place];
            call.name.push_str(&string(&part["function"]["name"]));
            call.text.push_str(&string(&part["function"]["arguments"]));
        }
        answer.ended = reason(&choice["finish_reason"]).or(answer.ended);
    }
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

pub fn reason(value: &Value) -> Option<&'static str> {
    Some(match value.as_str()? {
        "tool_calls" | "tool_use" => "call",
        "stop" | "end_turn" | "stop_sequence" => "end",
        "length" | "max_tokens" => "limit",
        other => panic!("{other}?"),
    })
}
