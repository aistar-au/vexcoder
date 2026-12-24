use super::{RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal, ToolCallId};
use crate::runtime::timestamp::UtcTimestamp;
use crate::state::ToolStatus;

/// The only place that names a call. The name stays unique after a restart and between processes.
fn new_call_id() -> ToolCallId {
    format!("tx_{}", uuid::Uuid::new_v4().simple())
}

/// The most bytes that the JSON text of one call's arguments may have, together with its names,
/// quotation marks and escapes. It is counted in UTF-8 after the frames are decoded and before the
/// text is parsed, so it is neither the size in the frames nor the size of the parsed values.
pub(super) const MAX_ARGUMENT_BYTES: usize = 1_048_576;

#[cfg(test)]
thread_local! {
    pub(super) static PARSED_ARGUMENT_BYTES: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// The arguments of one call as text, from the first fragment to the close.
#[derive(Debug, Clone)]
pub(super) enum ArgumentText {
    Open(String),
    TooLarge,
}

pub(super) enum Added {
    Kept,
    /// Said once, for the fragment that passes the limit. The text is dropped with it.
    PassedLimit,
    Ignored,
}

impl Default for ArgumentText {
    fn default() -> Self {
        Self::Open(String::new())
    }
}

impl ArgumentText {
    /// The text of a value that came with the start of a call. An empty object is no text.
    pub(super) fn from_start(arguments: &serde_json::Value) -> Self {
        match arguments.as_object() {
            Some(fields) if fields.is_empty() => Self::default(),
            _ => Self::Open(arguments.to_string()),
        }
    }

    pub(super) fn push(&mut self, fragment: &str) -> Added {
        match self {
            Self::TooLarge => Added::Ignored,
            Self::Open(text) if text.len() + fragment.len() > MAX_ARGUMENT_BYTES => {
                *self = Self::TooLarge;
                Added::PassedLimit
            }
            Self::Open(text) => {
                text.push_str(fragment);
                Added::Kept
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        matches!(self, Self::Open(text) if text.is_empty())
    }

    /// `None` when the text is not one object.
    pub(super) fn parse(&self) -> Option<serde_json::Value> {
        let Self::Open(text) = self else {
            return None;
        };
        #[cfg(test)]
        PARSED_ARGUMENT_BYTES.set(PARSED_ARGUMENT_BYTES.get() + text.len());
        serde_json::from_str(text)
            .ok()
            .filter(serde_json::Value::is_object)
    }
}

#[derive(Debug, Clone)]
pub(super) struct PendingToolCall {
    pub(super) runtime_id: ToolCallId,
    pub(super) name: String,
    pub(super) arguments: serde_json::Value,
    pub(super) text: ArgumentText,
    pub(super) started_at: UtcTimestamp,
}

impl RuntimeEnvelopeNormalizer {
    /// Names a call once. The name stays up to the last event. A name from a provider is never
    /// taken, whatever it looks like.
    pub(super) fn record_tool_call(
        &mut self,
        index: usize,
        source_id: String,
        name: String,
        arguments: serde_json::Value,
    ) -> RuntimeEnvelope {
        let runtime_id = new_call_id();
        let started_at = UtcTimestamp::now();
        self.streaming_tool_call_blocks
            .insert(index, runtime_id.clone());
        self.pending_tool_calls.insert(
            source_id,
            PendingToolCall {
                runtime_id: runtime_id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
                text: ArgumentText::default(),
                started_at,
            },
        );
        self.emit_signal(RuntimeSignal::ToolCallStarted {
            tool_call_id: runtime_id,
            tool_name: name,
            arguments,
            status: ToolStatus::Pending,
            started_at: started_at.wire_millis(),
        })
    }

    pub(super) fn record_tool_result(
        &mut self,
        source_id: &str,
        output: String,
        is_error: bool,
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
    ) -> RuntimeEnvelope {
        let completed_at = UtcTimestamp::now();
        // The server may answer a call that it did not show.
        let pending = self.pending_tool_calls.shift_remove(source_id);
        let started = pending.as_ref().map(|pending| pending.started_at);
        let started_at = started.map(UtcTimestamp::wire_millis);
        let duration_ms = started.map(|started| completed_at.elapsed_millis_since(started));
        let completed_at = completed_at.wire_millis();
        let (tool_call_id, tool_name) = match pending {
            Some(pending) => (pending.runtime_id, Some(pending.name)),
            None => (new_call_id(), None),
        };
        self.emit_signal(if is_error {
            RuntimeSignal::ToolCallFailed {
                evidence,
                tool_call_id,
                tool_name,
                status: ToolStatus::Error,
                started_at,
                completed_at,
                duration_ms,
                output,
            }
        } else {
            RuntimeSignal::ToolCallCompleted {
                evidence,
                tool_call_id,
                tool_name,
                status: ToolStatus::Complete,
                started_at,
                completed_at,
                duration_ms,
                output,
            }
        })
    }

    /// Passes a fragment on and keeps its text. Nothing reads the text before the call closes.
    pub(super) fn record_argument_fragment(
        &mut self,
        index: usize,
        tool_call_id: &ToolCallId,
        delta: String,
    ) -> Vec<RuntimeEnvelope> {
        let Some(pending) = self.pending_call(tool_call_id) else {
            return vec![self.emit_signal(RuntimeSignal::TranscriptBlockDelta { index, delta })];
        };
        if delta.is_empty() {
            return Vec::new();
        }
        if pending.text.is_empty() {
            // Fragments after an object at the start continue its text.
            pending.text = ArgumentText::from_start(&pending.arguments);
        }
        match pending.text.push(&delta) {
            Added::Kept => {}
            Added::PassedLimit => return vec![self.arguments_too_large()],
            Added::Ignored => return Vec::new(),
        }
        let shown = delta.clone();
        vec![
            self.emit_signal(RuntimeSignal::TranscriptBlockDelta { index, delta }),
            self.arguments_delta(tool_call_id, shown, None, false),
        ]
    }

    /// Parses the arguments of a call that closed. Without fragments an object from its start stays.
    pub(super) fn close_tool_arguments(
        &mut self,
        tool_call_id: &ToolCallId,
    ) -> Vec<RuntimeEnvelope> {
        let Some(pending) = self.pending_call(tool_call_id) else {
            return Vec::new();
        };
        let mut text = std::mem::take(&mut pending.text);
        if text.is_empty() && !pending.arguments.is_object() {
            text = ArgumentText::from_start(&pending.arguments);
        }
        if text.is_empty() || matches!(text, ArgumentText::TooLarge) {
            return Vec::new();
        }
        let arguments = text.parse();
        if let Some(arguments) = &arguments {
            pending.arguments = arguments.clone();
        }
        let broken = arguments.is_none();
        let last = self.arguments_delta(tool_call_id, String::new(), arguments, broken);
        let mut envelopes = vec![last];
        if broken {
            envelopes.push(self.emit_protocol_ingress_error(
                "incomplete_tool_arguments".into(),
                "Tool arguments did not form an object".into(),
            ));
        }
        envelopes
    }

    pub(super) fn arguments_too_large(&mut self) -> RuntimeEnvelope {
        self.emit_signal(RuntimeSignal::Error {
            code: "tool_arguments_too_large".into(),
            message: format!("Tool arguments exceed {MAX_ARGUMENT_BYTES} bytes"),
            recoverable: true,
        })
    }

    fn pending_call(&mut self, tool_call_id: &ToolCallId) -> Option<&mut PendingToolCall> {
        let mut calls = self.pending_tool_calls.values_mut();
        calls.find(|pending| pending.runtime_id == *tool_call_id)
    }

    fn arguments_delta(
        &mut self,
        tool_call_id: &ToolCallId,
        delta: String,
        arguments: Option<serde_json::Value>,
        invalid_json: bool,
    ) -> RuntimeEnvelope {
        let pending = self.pending_call(tool_call_id);
        let tool_name = pending.map(|pending| pending.name.clone());
        self.emit_signal(RuntimeSignal::ToolCallArgumentsDelta {
            tool_call_id: tool_call_id.clone(),
            tool_name,
            delta,
            status: ToolStatus::Pending,
            arguments,
            invalid_json,
        })
    }

    /// The event that started the call of this signal. The delta accumulator follows the calls too.
    pub(super) fn follow_call(&mut self, signal: &RuntimeSignal, frame_id: &str) -> Option<String> {
        match signal {
            RuntimeSignal::ToolCallStarted {
                tool_call_id,
                tool_name,
                arguments,
                ..
            } => {
                self.call_frames
                    .insert(tool_call_id.clone(), frame_id.to_string());
                self.start_tool_accumulator(tool_call_id, tool_name);
                // A call can come with its arguments.
                if arguments
                    .as_object()
                    .is_none_or(|fields| !fields.is_empty())
                {
                    self.accumulate_tool_delta(tool_call_id, &arguments.to_string());
                    self.finish_tool_accumulator(tool_call_id);
                }
                None
            }
            RuntimeSignal::ToolCallArgumentsDelta {
                tool_call_id,
                delta,
                arguments,
                invalid_json,
                ..
            } => {
                if !delta.is_empty() {
                    self.accumulate_tool_delta(tool_call_id, delta);
                }
                if arguments.is_some() || *invalid_json {
                    self.finish_tool_accumulator(tool_call_id);
                }
                self.call_frames.get(tool_call_id).cloned()
            }
            RuntimeSignal::ToolCallStatusUpdated { tool_call_id, .. } => {
                self.call_frames.get(tool_call_id).cloned()
            }
            RuntimeSignal::ToolCallCompleted { tool_call_id, .. }
            | RuntimeSignal::ToolCallFailed { tool_call_id, .. } => {
                self.finish_tool_accumulator(tool_call_id);
                self.call_frames.remove(tool_call_id)
            }
            RuntimeSignal::PulseEnd { .. } => {
                for (tool_call_id, _) in std::mem::take(&mut self.call_frames) {
                    self.finish_tool_accumulator(&tool_call_id);
                }
                None
            }
            _ => None,
        }
    }

    fn start_tool_accumulator(&self, tool_call_id: &ToolCallId, name: &str) {
        let Some(delta_accumulator) = &self.delta_accumulator else {
            return;
        };

        if let Err(error) = delta_accumulator.start_tool(
            tool_call_id.clone(),
            self.task_id.clone(),
            name.to_string(),
        ) {
            tracing::debug!(%error, tool_call_id = %tool_call_id, "failed to start tool delta accumulation");
        }
    }

    fn accumulate_tool_delta(&self, tool_call_id: &ToolCallId, delta: &str) {
        let Some(delta_accumulator) = &self.delta_accumulator else {
            return;
        };

        if let Err(error) = delta_accumulator.accumulate(tool_call_id, delta) {
            tracing::debug!(%error, tool_call_id = %tool_call_id, "failed to accumulate tool delta");
        }
    }

    fn finish_tool_accumulator(&self, tool_call_id: &ToolCallId) {
        let Some(delta_accumulator) = &self.delta_accumulator else {
            return;
        };

        delta_accumulator.finish(tool_call_id);
    }
}
