use super::{RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal, ToolCallId};
use crate::pulse_evidence::note_changed_files_from_tool_call;
use crate::runtime::timestamp::UtcTimestamp;
use crate::state::{StreamBlock, ToolStatus};

/// Reads both forms: `tx_` with a UUID, and `tx_` with a number and four digits of older records.
fn is_canonical_call_id(id: &str) -> bool {
    let hex = |text: &str, len| text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit());
    let Some(name) = id.strip_prefix("tx_") else {
        return false;
    };
    match name.split_once('_') {
        Some((number, end)) => number.parse::<u32>().is_ok() && hex(end, 4),
        None => hex(name, 32),
    }
}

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
    /// The newest fragment, passed on together with the next one or with the arguments.
    waiting: Option<String>,
    pub(super) start_frame_id: String,
    pub(super) started_at: UtcTimestamp,
}

impl RuntimeEnvelopeNormalizer {
    pub(super) fn record_tool_call(
        &mut self,
        source_id: String,
        name: String,
        arguments: serde_json::Value,
    ) -> RuntimeEnvelope {
        let runtime_id = self.canonical_call_id(&source_id);
        let started_at = UtcTimestamp::now();
        let envelope = self.next_envelope(RuntimeSignal::ToolCallStarted {
            tool_call_id: runtime_id.clone(),
            tool_name: name.clone(),
            arguments: arguments.clone(),
            status: ToolStatus::Pending,
            started_at: started_at.wire_millis(),
        });
        self.pending_tool_calls.insert(
            source_id,
            PendingToolCall {
                runtime_id: runtime_id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
                text: ArgumentText::default(),
                waiting: None,
                start_frame_id: envelope.frame_id.clone(),
                started_at,
            },
        );
        self.start_tool_accumulator(&runtime_id, &name);
        self.seed_tool_accumulator(&runtime_id, &arguments);

        envelope
    }

    /// A block for a call that is already pending changes its state. It is not a new call, so it
    /// keeps the identity the client knows. `None` when the block starts a call.
    pub(super) fn update_pending_tool_call(
        &mut self,
        block: &StreamBlock,
    ) -> Option<Vec<RuntimeEnvelope>> {
        let StreamBlock::ToolCall {
            id, input, status, ..
        } = block
        else {
            return None;
        };
        let pending = self.pending_tool_calls.get_mut(id)?;
        let (tool_call_id, parent) = (pending.runtime_id.clone(), pending.start_frame_id.clone());
        let mut signals = Vec::new();
        if pending.arguments != *input {
            pending.arguments = input.clone();
            pending.text = ArgumentText::default();
            signals.push(RuntimeSignal::ToolCallArgumentsDelta {
                tool_call_id: tool_call_id.clone(),
                tool_name: Some(pending.name.clone()),
                delta: String::new(),
                status: status.clone(),
                arguments: Some(input.clone()),
                invalid_json: false,
            });
        }
        signals.push(RuntimeSignal::ToolCallStatusUpdated {
            tool_call_id,
            status: status.clone(),
        });
        Some(
            signals
                .into_iter()
                .map(|signal| self.next_envelope_with_context(signal, None, Some(parent.clone())))
                .collect(),
        )
    }

    pub(super) fn record_tool_result(
        &mut self,
        source_id: &str,
        output: String,
        is_error: bool,
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
    ) -> RuntimeEnvelope {
        let evidence = evidence.or_else(|| {
            Some(Box::new(crate::tool_evidence::Evidence::text(
                crate::tool_evidence::Source::Builtin,
                output.clone(),
                is_error,
            )))
        });
        let completed_at = UtcTimestamp::now();
        let completed_at_value = completed_at.wire_millis();
        if let Some(pending) = self.pending_tool_calls.shift_remove(source_id) {
            self.finish_tool_accumulator(&pending.runtime_id);
            if !is_error {
                note_changed_files_from_tool_call(
                    &mut self.turn_changed_files,
                    &pending.name,
                    &pending.arguments,
                );
            }
            let duration_ms = completed_at.elapsed_millis_since(pending.started_at);
            let signal = if is_error {
                RuntimeSignal::ToolCallFailed {
                    evidence,
                    tool_call_id: pending.runtime_id,
                    tool_name: Some(pending.name),
                    status: ToolStatus::Error,
                    started_at: Some(pending.started_at.wire_millis()),
                    completed_at: completed_at_value,
                    duration_ms: Some(duration_ms),
                    output,
                }
            } else {
                RuntimeSignal::ToolCallCompleted {
                    evidence,
                    tool_call_id: pending.runtime_id,
                    tool_name: Some(pending.name),
                    status: ToolStatus::Complete,
                    started_at: Some(pending.started_at.wire_millis()),
                    completed_at: completed_at_value,
                    duration_ms: Some(duration_ms),
                    output,
                }
            };
            return self.next_envelope_with_context(signal, None, Some(pending.start_frame_id));
        }

        let id = if source_id.starts_with("tx_") {
            source_id.to_owned()
        } else {
            new_call_id()
        };
        self.next_envelope(if is_error {
            RuntimeSignal::ToolCallFailed {
                evidence,
                tool_call_id: id,
                tool_name: None,
                status: ToolStatus::Error,
                started_at: None,
                completed_at: completed_at_value,
                duration_ms: None,
                output,
            }
        } else {
            RuntimeSignal::ToolCallCompleted {
                evidence,
                tool_call_id: id,
                tool_name: None,
                status: ToolStatus::Complete,
                started_at: None,
                completed_at: completed_at_value,
                duration_ms: None,
                output,
            }
        })
    }

    /// Passes a fragment on and keeps its text. Nothing reads the text before the call closes.
    pub(super) fn record_argument_fragment(
        &mut self,
        index: usize,
        tool_call_id: &ToolCallId,
        fragment: &str,
    ) -> Vec<RuntimeEnvelope> {
        let live = self.reads_a_provider();
        let Some(pending) = self.pending_call(tool_call_id) else {
            return vec![self.block_delta(index, fragment)];
        };
        if fragment.is_empty() {
            return Vec::new();
        }
        if pending.text.is_empty() {
            // Fragments after an object at the start continue its text.
            pending.text = ArgumentText::from_start(&pending.arguments);
        }
        match pending.text.push(fragment) {
            Added::Kept => {}
            Added::PassedLimit => return vec![self.arguments_too_large()],
            Added::Ignored => return Vec::new(),
        }
        // Behind the ingress one fragment waits, so the last one can carry the arguments.
        let shown = match live {
            true => Some(fragment.to_string()),
            false => pending.waiting.replace(fragment.to_string()),
        };
        self.accumulate_tool_delta(tool_call_id, fragment);
        let mut envelopes = vec![self.block_delta(index, fragment)];
        if let Some(delta) = shown {
            envelopes.push(self.arguments_delta(tool_call_id, delta, None, false));
        }
        envelopes
    }

    /// Parses the arguments of a call that closed. Without fragments an object from its start stays.
    pub(super) fn close_tool_arguments(
        &mut self,
        tool_call_id: &ToolCallId,
    ) -> Vec<RuntimeEnvelope> {
        self.finish_tool_accumulator(tool_call_id);
        let Some(pending) = self.pending_call(tool_call_id) else {
            return Vec::new();
        };
        let delta = pending.waiting.take().unwrap_or_default();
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
        let mut envelopes = vec![self.arguments_delta(tool_call_id, delta, arguments, broken)];
        if broken && self.reads_a_provider() {
            envelopes.push(self.incomplete_arguments("Tool arguments did not form an object"));
        }
        envelopes
    }

    pub(super) fn incomplete_arguments(&mut self, message: &str) -> RuntimeEnvelope {
        self.emit_protocol_ingress_error("incomplete_tool_arguments".into(), message.into())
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
        let (tool_name, parent_frame_id) = pending
            .map(|pending| (pending.name.clone(), pending.start_frame_id.clone()))
            .unzip();
        self.next_envelope_with_context(
            RuntimeSignal::ToolCallArgumentsDelta {
                tool_call_id: tool_call_id.clone(),
                tool_name,
                delta,
                status: ToolStatus::Pending,
                arguments,
                invalid_json,
            },
            None,
            parent_frame_id,
        )
    }

    /// Closes the calls that are still open when the pulse ends, and forgets all of them.
    pub(super) fn drop_pending_calls(&mut self) -> Vec<RuntimeEnvelope> {
        let mut envelopes = Vec::new();
        for (_, runtime_id) in std::mem::take(&mut self.streaming_tool_call_blocks) {
            envelopes.extend(self.close_tool_arguments(&runtime_id));
        }
        for pending in self.pending_tool_calls.values() {
            self.finish_tool_accumulator(&pending.runtime_id);
        }
        self.pending_tool_calls.clear();
        self.block_sources.clear();
        envelopes
    }

    pub(super) fn resolve_changed_files(&self, changed_files: Vec<String>) -> Vec<String> {
        if changed_files.is_empty() {
            self.turn_changed_files.iter().cloned().collect()
        } else {
            changed_files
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

    fn seed_tool_accumulator(&self, tool_call_id: &ToolCallId, arguments: &serde_json::Value) {
        let Some(delta_accumulator) = &self.delta_accumulator else {
            return;
        };

        let Ok(serialized) = serde_json::to_string(arguments) else {
            return;
        };
        if serialized == "{}" {
            return;
        }

        if let Err(error) = delta_accumulator.accumulate(tool_call_id, &serialized) {
            tracing::debug!(%error, tool_call_id = %tool_call_id, "failed to seed tool delta accumulation");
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

    /// Ingress names a call once. Behind it the name stays, up to the last event. A name from a
    /// provider is never taken, whatever it looks like.
    fn canonical_call_id(&self, source_id: &str) -> ToolCallId {
        if !self.reads_a_provider() && is_canonical_call_id(source_id) {
            return source_id.to_string();
        }
        new_call_id()
    }
}
