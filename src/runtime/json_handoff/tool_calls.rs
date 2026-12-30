use super::OrderError;
use super::{RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal, ToolCallId};
use crate::pulse_evidence::note_changed_files_from_tool_call;
use crate::runtime::delta_accumulator::AccumulationError;
use crate::runtime::timestamp::UtcTimestamp;
use crate::state::ToolStatus;

pub(super) fn serialize_tool_arguments(arguments: &serde_json::Value) -> String {
    match arguments {
        serde_json::Value::Object(map) if map.is_empty() => String::new(),
        _ => serde_json::to_string(arguments).unwrap_or_default(),
    }
}

#[derive(Debug, Clone)]
pub(super) struct PendingToolCall {
    pub(super) runtime_id: ToolCallId,
    pub(super) name: String,
    pub(super) arguments: serde_json::Value,
    pub(super) raw_arguments: String,
    pub(super) start_frame_id: String,
    pub(super) started_at: UtcTimestamp,
}

#[derive(Debug, Clone)]
pub(super) struct PendingToolCallContext {
    pub(super) name: String,
    pub(super) start_frame_id: String,
}

pub(super) enum ResultReference<'a> {
    Server,
    Provider(&'a str),
    Runtime(&'a str),
}

impl RuntimeEnvelopeNormalizer {
    pub(super) fn normalize_grammar_tool_call(
        &mut self,
        tool_call_value: &serde_json::Value,
    ) -> Result<RuntimeEnvelope, OrderError> {
        let name = tool_call_value
            .get("name")
            .and_then(|n| n.as_str())
            .ok_or(OrderError::Correlation)?;
        let arguments = tool_call_value
            .get("arguments")
            .filter(|a| a.is_object())
            .ok_or(OrderError::Correlation)?;
        self.start_call(None, name.to_owned(), arguments.clone())
    }

    pub(super) fn record_tool_call(
        &mut self,
        source_id: String,
        name: String,
        arguments: serde_json::Value,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.start_call(Some(source_id), name, arguments)
    }

    fn start_call(
        &mut self,
        source_id: Option<String>,
        name: String,
        arguments: serde_json::Value,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.reserve(2)?;
        if source_id
            .as_ref()
            .is_some_and(|id| id.is_empty() || self.pending_tool_calls.contains_key(id))
            || !arguments.is_object()
        {
            return Err(OrderError::Correlation);
        }
        let runtime_id = self.upcoming_tool_call_id()?;
        let source_id = source_id.unwrap_or_else(|| runtime_id.clone());
        let started_at = UtcTimestamp::now();
        let envelope = self.next_envelope(RuntimeSignal::ToolCallStarted {
            tool_call_id: runtime_id.clone(),
            tool_name: name.clone(),
            arguments: arguments.clone(),
            status: ToolStatus::Pending,
            started_at: started_at.wire_millis(),
        })?;
        // Only a validated start consumes an ID. Exclusive access to this
        // normalizer keeps the checked value stable until commit.
        self.generate_tool_call_id()?;
        self.pending_tool_calls.insert(
            source_id,
            PendingToolCall {
                runtime_id: runtime_id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
                raw_arguments: serialize_tool_arguments(&arguments),
                start_frame_id: envelope.frame_id.clone(),
                started_at,
            },
        );
        self.pending_tool_call_contexts.insert(
            runtime_id.clone(),
            PendingToolCallContext {
                name: name.clone(),
                start_frame_id: envelope.frame_id.clone(),
            },
        );
        self.start_tool_accumulator(&runtime_id, &name);
        self.seed_tool_accumulator(&runtime_id, &arguments);

        Ok(envelope)
    }

    pub(super) fn record_tool_result(
        &mut self,
        reference: ResultReference<'_>,
        output: String,
        is_error: bool,
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.reserve(0)?;
        let evidence = evidence.or_else(|| {
            Some(Box::new(crate::tool_evidence::Evidence::text(
                crate::tool_evidence::Source::Builtin,
                output.clone(),
                is_error,
            )))
        });
        let completed_at = UtcTimestamp::now();
        let completed_at_value = completed_at.wire_millis();
        // Only the private adapter may receive a provider result without
        // a matching start. Publication always requires the task's own start.
        let matched = match reference {
            ResultReference::Server => None,
            ResultReference::Provider(id) => self.pending_tool_calls.get(id).map(|call| (id, call)),
            ResultReference::Runtime(id) => Some((
                id,
                self.pending_tool_calls
                    .get(id)
                    .ok_or(OrderError::Correlation)?,
            )),
        };
        let (tool_call_id, tool_name, started_at, duration_ms, linked) = match matched {
            Some((_, call)) => (
                call.runtime_id.clone(),
                Some(call.name.clone()),
                Some(call.started_at.wire_millis()),
                Some(completed_at.elapsed_millis_since(call.started_at)),
                Some(call.start_frame_id.clone()),
            ),
            None if self.publication.is_none() => {
                self.reserve(1)?;
                (self.generate_tool_call_id()?, None, None, None, None)
            }
            None => return Err(OrderError::Correlation),
        };
        let key = matched.map(|(id, _)| id);
        let signal = if is_error {
            RuntimeSignal::ToolCallFailed {
                evidence,
                tool_call_id,
                tool_name,
                status: ToolStatus::Error,
                started_at,
                completed_at: completed_at_value,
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
                completed_at: completed_at_value,
                duration_ms,
                output,
            }
        };
        let frame = self.next_envelope_with_context(signal, None, linked)?;
        let Some(source_id) = key else {
            return Ok(frame);
        };
        let pending = self
            .pending_tool_calls
            .shift_remove(source_id)
            .expect("validated pending result");
        self.pending_tool_call_contexts.remove(&pending.runtime_id);
        self.finish_tool_accumulator(&pending.runtime_id);
        if !is_error {
            note_changed_files_from_tool_call(
                &mut self.turn_changed_files,
                &pending.name,
                &pending.arguments,
            );
        }
        Ok(frame)
    }

    pub(super) fn record_tool_call_arguments_delta(
        &mut self,
        tool_call_id: &ToolCallId,
        delta: &str,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.reserve(1)?;
        let (tool_name, parent_frame_id) = self
            .pending_tool_call_contexts
            .get(tool_call_id)
            .map(|pending| {
                (
                    Some(pending.name.clone()),
                    Some(pending.start_frame_id.clone()),
                )
            })
            .ok_or(OrderError::Correlation)?;
        let invalid_json = matches!(
            self.accumulate_tool_delta(tool_call_id, delta),
            Some(AccumulationError::MalformedPartial)
        );
        let arguments = self.append_pending_tool_delta(tool_call_id, delta);

        self.next_envelope_with_context(
            RuntimeSignal::ToolCallArgumentsDelta {
                tool_call_id: tool_call_id.clone(),
                tool_name,
                delta: delta.to_string(),
                status: ToolStatus::Pending,
                arguments,
                invalid_json,
            },
            None,
            parent_frame_id,
        )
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

    pub(super) fn accumulate_tool_delta(
        &self,
        tool_call_id: &ToolCallId,
        delta: &str,
    ) -> Option<AccumulationError> {
        let Some(delta_accumulator) = &self.delta_accumulator else {
            return None;
        };

        if let Err(error) = delta_accumulator.accumulate(tool_call_id, delta) {
            tracing::debug!(%error, tool_call_id = %tool_call_id, "failed to accumulate tool delta");
            return Some(error);
        }

        None
    }

    pub(super) fn finish_tool_accumulator(&self, tool_call_id: &ToolCallId) {
        let Some(delta_accumulator) = &self.delta_accumulator else {
            return;
        };

        delta_accumulator.finish(tool_call_id);
    }

    fn append_pending_tool_delta(
        &mut self,
        tool_call_id: &ToolCallId,
        delta: &str,
    ) -> Option<serde_json::Value> {
        let pending = self
            .pending_tool_calls
            .values_mut()
            .find(|pending| pending.runtime_id == *tool_call_id)?;

        pending.raw_arguments.push_str(delta);
        let arguments = crate::api::stream::strict_json::parse(&pending.raw_arguments).ok()?;
        pending.arguments = arguments.clone();
        Some(arguments)
    }

    pub(super) fn finish_pending_tool_accumulations(&self) {
        for pending in self.pending_tool_calls.values() {
            self.finish_tool_accumulator(&pending.runtime_id);
        }
    }

    pub(super) fn upcoming_tool_call_id(&self) -> Result<ToolCallId, OrderError> {
        let next = self
            .tool_id_counter
            .load(std::sync::atomic::Ordering::SeqCst)
            .checked_add(1)
            .ok_or(OrderError::Exhausted)?;
        Ok(format!("tx_{next}_{:04x}", self.pulse as u16))
    }

    pub(super) fn generate_tool_call_id(&self) -> Result<ToolCallId, OrderError> {
        super::generate_tool_call_id(&self.tool_id_counter, self.pulse as u16)
    }
}
