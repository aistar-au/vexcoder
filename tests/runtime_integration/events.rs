//! One form for the events of a pulse, and the checks on the names of its calls.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use vexcoder::runtime::{RuntimeEnvelope, RuntimeSignal, UiUpdate};
use vexcoder::state::{StreamBlock, ToolStatus};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Start {
        call: String,
        tool: String,
        arguments: Value,
    },
    Arguments {
        call: String,
        arguments: Value,
    },
    Status {
        call: String,
        status: ToolStatus,
    },
    Result {
        call: String,
        is_error: bool,
        output: String,
    },
    /// Names no call today (#453).
    Approval {
        tool: Option<String>,
    },
    Line(String),
    Text(String),
    Error(String),
}

impl Event {
    pub fn call(&self) -> Option<String> {
        self.clone().call_mut().cloned()
    }

    pub fn call_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Start { call, .. }
            | Self::Arguments { call, .. }
            | Self::Status { call, .. }
            | Self::Result { call, .. } => Some(call),
            _ => None,
        }
    }
}

/// Collects events. Text in pieces becomes one text, and equal arguments are reported once.
#[derive(Default)]
pub struct Log {
    pub events: Vec<Event>,
    arguments: HashMap<String, Value>,
    call_blocks: HashSet<usize>,
    pub ended: bool,
    /// Every error of the pulse, also after the first one ended it.
    pub errors: usize,
}

impl Log {
    fn start(&mut self, call: &str, tool: &str, arguments: &Value) {
        self.arguments.insert(call.into(), arguments.clone());
        self.events.push(Event::Start {
            call: call.into(),
            tool: tool.into(),
            arguments: arguments.clone(),
        });
    }

    fn arguments(&mut self, call: &str, arguments: &Value) {
        if self.arguments.get(call) != Some(arguments) {
            self.arguments.insert(call.into(), arguments.clone());
            self.events.push(Event::Arguments {
                call: call.into(),
                arguments: arguments.clone(),
            });
        }
    }

    fn status(&mut self, call: &str, status: &ToolStatus) {
        self.events.push(Event::Status {
            call: call.into(),
            status: status.clone(),
        });
    }

    fn result(&mut self, call: &str, is_error: bool, output: &str) {
        self.events.push(Event::Result {
            call: call.into(),
            is_error,
            output: output.into(),
        });
    }

    fn text(&mut self, text: &str) {
        match self.events.last_mut() {
            _ if text.is_empty() => {}
            Some(Event::Text(open)) => open.push_str(text),
            _ => self.events.push(Event::Text(text.into())),
        }
    }

    fn block(&mut self, index: usize, block: &StreamBlock) {
        if matches!(block, StreamBlock::ToolCall { .. }) {
            self.call_blocks.insert(index);
        } else {
            self.call_blocks.remove(&index);
        }
        if let StreamBlock::FinalText { content } | StreamBlock::Thinking { content, .. } = block {
            self.text(content);
        }
    }

    /// What the runtime hands to the TUI.
    pub fn update(&mut self, update: &UiUpdate) {
        self.errors += usize::from(matches!(update, UiUpdate::Error(_)));
        if self.ended {
            return;
        }
        match update {
            UiUpdate::StreamBlockStart { index, block } => {
                self.block(*index, block);
                match block {
                    StreamBlock::ToolCall {
                        id, input, status, ..
                    } if self.arguments.contains_key(id) => {
                        self.arguments(id, input);
                        self.status(id, status);
                    }
                    StreamBlock::ToolCall {
                        id, name, input, ..
                    } => self.start(id, name, input),
                    StreamBlock::ToolResult {
                        tool_call_id,
                        output,
                        is_error,
                        ..
                    } => self.result(tool_call_id, *is_error, output),
                    _ => {}
                }
            }
            UiUpdate::StreamDelta(text) => self.text(text),
            UiUpdate::StreamBlockDelta { index, delta } if !self.call_blocks.contains(index) => {
                self.text(delta);
            }
            UiUpdate::ToolCallArgumentsUpdated {
                tool_call_id,
                arguments,
                ..
            } => self.arguments(tool_call_id, arguments),
            UiUpdate::ToolApprovalRequest(request) => self.events.push(Event::Approval {
                tool: Some(request.tool_name.clone()),
            }),
            UiUpdate::TranscriptLine(line) => self.events.push(Event::Line(line.clone())),
            UiUpdate::Error(message) => {
                self.events.push(Event::Error(message.clone()));
                self.ended = true;
            }
            UiUpdate::PulseComplete => self.ended = true,
            _ => {}
        }
    }

    /// What the local API sends.
    pub fn envelope(&mut self, envelope: &RuntimeEnvelope) {
        if self.ended {
            return;
        }
        match &envelope.signal {
            RuntimeSignal::TranscriptBlockStart { index, block } => self.block(*index, block),
            RuntimeSignal::TranscriptBlockDelta { index, delta }
                if !self.call_blocks.contains(index) =>
            {
                self.text(delta);
            }
            RuntimeSignal::ToolCallStarted {
                tool_call_id,
                tool_name,
                arguments,
                ..
            } => self.start(tool_call_id, tool_name, arguments),
            RuntimeSignal::ToolCallArgumentsDelta {
                tool_call_id,
                arguments: Some(arguments),
                ..
            } => self.arguments(tool_call_id, arguments),
            RuntimeSignal::ToolCallStatusUpdated {
                tool_call_id,
                status,
            } => self.status(tool_call_id, status),
            RuntimeSignal::ToolCallCompleted {
                tool_call_id,
                output,
                ..
            } => self.result(tool_call_id, false, output),
            RuntimeSignal::ToolCallFailed {
                tool_call_id,
                output,
                ..
            } => self.result(tool_call_id, true, output),
            RuntimeSignal::ApprovalRequest { tool_name, .. } => {
                self.events.push(Event::Approval {
                    tool: tool_name.clone(),
                });
            }
            RuntimeSignal::TranscriptLine { line } => self.events.push(Event::Line(line.clone())),
            RuntimeSignal::Error { message, .. } => self.events.push(Event::Error(message.clone())),
            RuntimeSignal::PulseEnd { .. } => self.ended = true,
            _ => {}
        }
    }
}

/// Gives each name the order in which it first appears.
#[derive(Default)]
pub struct Labels(BTreeMap<String, String>);

impl Labels {
    pub fn of(&mut self, id: &str) -> String {
        let next = format!("call-{}", self.0.len() + 1);
        self.0.entry(id.to_string()).or_insert(next).clone()
    }
}

/// Every event of a call must carry the name of its start, and no two starts may share one.
pub fn check_call_names(events: &[Event]) -> Result<(), String> {
    let mut started = HashSet::new();
    let mut results = HashSet::new();
    for event in events {
        match event.clone() {
            Event::Start { call, .. } if !started.insert(call.clone()) => {
                return Err(format!("two calls share the name {call}"));
            }
            Event::Result { call, .. } if !results.insert(call.clone()) => {
                return Err(format!("two results for {call}"));
            }
            other => {
                if let Some(call) = other.call()
                    && !started.contains(&call)
                {
                    return Err(format!("no start carries the name of {event:?}"));
                }
            }
        }
    }
    Ok(())
}

pub fn label(events: &[Event]) -> Vec<Event> {
    let mut labels = Labels::default();
    let mut events = events.to_vec();
    for event in &mut events {
        if let Some(call) = event.call_mut() {
            *call = labels.of(call);
        }
    }
    events
}
