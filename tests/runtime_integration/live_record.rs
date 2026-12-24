//! One recorded task of a real model: what was on the wire, what the runtime made of it, and what
//! was in the files. The runtime's side is read with its own types only.

use super::envelopes::document;
use super::provider::Protocol;
use super::readbacks::told;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use vexcoder::runtime::{PulseEntry, RuntimeEnvelope};

#[derive(Deserialize)]
pub struct Record {
    pub scene: String,
    pub protocol: String,
    pub task: String,
    /// Files that differ from the start, with their text. None: the file is gone.
    pub changed: BTreeMap<String, Option<String>>,
    pub test_after: Option<TestRun>,
    pub approvals: Vec<Approval>,
    pub requests: Vec<Exchange>,
    pub events: Vec<Event>,
}

#[derive(Deserialize)]
pub struct TestRun {
    pub exit: i32,
}

#[derive(Deserialize)]
pub struct Approval {
    pub call: String,
    pub approved: bool,
}

#[derive(Deserialize)]
pub struct Event {
    pub event: RuntimeEnvelope,
}

/// A request to the model and the answer, byte for byte as it was streamed.
#[derive(Deserialize)]
pub struct Exchange {
    pub changed_files: Vec<String>,
    pub request: Value,
    #[serde(default)]
    pub response: String,
    /// What the recorder took out of the answer.
    pub fault: Option<Value>,
}

/// What the model wrote as one call: the pieces of the stream, joined and not interpreted.
#[derive(Clone, Default)]
pub struct Sent {
    pub name: String,
    pub arguments: String,
}

#[derive(Default)]
pub struct Answer {
    pub calls: Vec<Sent>,
    pub text: String,
    /// The output limit ended it.
    pub cut: bool,
    pub prompt: u64,
}

impl Exchange {
    pub fn answer(&self, protocol: Protocol) -> Answer {
        let mut answer = Answer::default();
        let mut calls: BTreeMap<u64, Sent> = BTreeMap::new();
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let data = self
            .response
            .lines()
            .filter_map(|l| l.strip_prefix("data: {"));
        for line in data {
            let data: Value = serde_json::from_str(&format!("{{{line}")).unwrap();
            let timings = &data["timings"];
            if let (Some(read), Some(kept)) =
                (timings["prompt_n"].as_u64(), timings["cache_n"].as_u64())
            {
                answer.prompt = read + kept;
            }
            match protocol {
                Protocol::ChatCompat => {
                    let choice = &data["choices"][0];
                    answer.text += &text(&choice["delta"]["content"]);
                    answer.cut |= choice["finish_reason"] == "length";
                    for part in choice["delta"]["tool_calls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                    {
                        let call = calls.entry(part["index"].as_u64().unwrap()).or_default();
                        call.name += &text(&part["function"]["name"]);
                        call.arguments += &text(&part["function"]["arguments"]);
                    }
                }
                Protocol::MessagesV1 => {
                    let index = data["index"].as_u64().unwrap_or_default();
                    answer.text += &text(&data["delta"]["text"]);
                    answer.cut |= data["delta"]["stop_reason"] == "max_tokens";
                    if data["content_block"]["type"] == "tool_use" {
                        calls.entry(index).or_default().name = text(&data["content_block"]["name"]);
                    }
                    if data["delta"]["type"] == "input_json_delta" {
                        let part = text(&data["delta"]["partial_json"]);
                        calls.entry(index).or_default().arguments += &part;
                    }
                }
            }
        }
        answer.calls = calls.into_values().collect();
        answer
    }

    pub fn limit(&self) -> u64 {
        let names = ["max_tokens", "max_completion_tokens"].iter();
        let mut limits = names.filter_map(|name| self.request[name].as_u64());
        limits.next().unwrap_or_default()
    }

    /// The request after the round limit, without tools.
    pub fn asks_only_for_the_answer(&self) -> bool {
        let limit = "You have reached the tool-call budget for this turn.";
        self.request.get("tools").is_none() && self.request["messages"].to_string().contains(limit)
    }

    /// The result of one call, as this request tells it to the model.
    pub fn told(&self, call: &str) -> Option<String> {
        let mut told = told(&self.request["messages"]).into_iter();
        told.find_map(|(id, text)| (id == call).then_some(text))
    }

    /// The schema of each tool that the model was offered.
    pub fn schemas(&self) -> HashMap<String, Value> {
        let tools = self.request["tools"].as_array().into_iter().flatten();
        let schema = |tool: &Value| {
            let tool = tool.get("function").unwrap_or(tool);
            let schema = tool.get("parameters").or(tool.get("input_schema"));
            (
                tool["name"].as_str().unwrap().into(),
                schema.unwrap().clone(),
            )
        };
        tools.map(schema).collect()
    }
}

/// One call of the runtime.
#[derive(Debug)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
    pub output: Option<String>,
    pub failed: bool,
    pub results: usize,
    /// How often it began to run.
    pub runs: usize,
    /// The answer that it belongs to.
    pub answer: usize,
}

impl Record {
    pub fn read(text: &str) -> Self {
        serde_json::from_str(text).expect("a record, with events of the runtime")
    }

    pub fn protocol(&self) -> Protocol {
        match self.protocol.as_str() {
            "chat" => Protocol::ChatCompat,
            _ => Protocol::MessagesV1,
        }
    }

    pub fn envelopes(&self) -> Vec<RuntimeEnvelope> {
        self.events
            .iter()
            .map(|event| event.event.clone())
            .collect()
    }

    /// The calls in the task document that the runtime makes of the events. A call belongs to an
    /// answer by its order, because no event names the answer.
    pub fn calls(&self, answers: &[Answer]) -> Vec<Call> {
        let doc = document(&self.envelopes());
        let entries = &doc.completed_turns[0].entries;
        let of = answers.iter().enumerate();
        let mut of = of.flat_map(|(n, answer)| answer.calls.iter().map(move |_| n));
        let mut calls = Vec::new();
        for entry in entries {
            if let PulseEntry::ToolCall {
                id, name, input, ..
            } = entry
            {
                calls.push(Call {
                    id: id.clone(),
                    name: name.clone(),
                    input: input.clone(),
                    output: None,
                    failed: false,
                    results: 0,
                    runs: self.runs(id),
                    answer: of.next().unwrap_or(usize::MAX),
                });
            }
        }
        for entry in entries {
            if let PulseEntry::ToolResult {
                tool_call_id,
                output,
                is_error,
                ..
            } = entry
            {
                let call = calls.iter_mut().find(|call| call.id == *tool_call_id);
                let call = call.expect("the result names a call");
                call.output = Some(output.clone());
                call.failed = *is_error;
                call.results += 1;
            }
        }
        calls
    }

    fn runs(&self, id: &str) -> usize {
        let block = |event: &Event| serde_json::to_value(&event.event.signal).unwrap();
        let blocks = self.events.iter().map(block).filter(|signal| {
            signal["type"] == "transcript_block_start"
                && signal["block"]["id"] == id
                && signal["block"]["status"] == "executing"
        });
        blocks.count()
    }
}
