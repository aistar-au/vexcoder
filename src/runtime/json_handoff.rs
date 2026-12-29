use super::UiUpdate;
use crate::pulse_evidence::{SummaryRecord, TurnEvidenceRecord, command_evidence_from_tool_result};
use crate::runtime::AssistantPhase;
use crate::runtime::delta_accumulator::DeltaAccumulator;
use crate::runtime::timestamp::UtcTimestamp;
use crate::state::{StreamBlock, ToolStatus};
use crate::types::{ContentBlock, StreamChunkMetadata};
use crate::usage::PulseTokens;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

mod derived;
mod protocol_ingress;
mod tool_calls;

use self::derived::{DerivedTurnState, turn_tokens_from_usage};
pub use self::derived::{approval_request_signal, token_usage_from_turn_tokens};
use self::protocol_ingress::ProtocolIngressState;
use self::tool_calls::{PendingToolCall, PendingToolCallContext};

mod publication;

#[derive(thiserror::Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderError {
    #[error("runtime position exhausted")]
    Exhausted,
    #[error("invalid runtime correlation")]
    Correlation,
    #[error("invalid runtime envelope")]
    InvalidFrame,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[schemars(deny_unknown_fields)]
#[schemars(extend("$id" = "https://vexcoder.com/schemas/runtime_envelope_v1.json"))]
pub struct RuntimeEnvelope {
    #[schemars(extend("const" = 1))]
    pub version: u16,
    #[schemars(extend("minLength" = 1))]
    pub task_id: String,
    #[schemars(extend("minimum" = 1))]
    pub pulse: u32,
    #[schemars(extend("minimum" = 1))]
    pub seq: u64,
    #[schemars(extend("minLength" = 1))]
    pub frame_id: String,
    #[schemars(extend("format" = "date-time"))]
    pub emitted_at: String,
    pub source: RuntimeEnvelopeSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("minLength" = 1))]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("minLength" = 1))]
    pub parent_frame_id: Option<String>,
    pub signal: RuntimeSignal,
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) call_origin: Option<CallOrigin>,
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) recovery: Option<CallRecovery>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CallRecovery {
    BrokenWritten,
    Cut {
        edit: bool,
        rename: Option<(String, String)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CallOrigin {
    Native {
        id: String,
    },
    RejectedNative {
        id: String,
    },
    Written {
        text: String,
        source: crate::api::stream::text_normaliser::ArgumentSource,
    },
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeEnvelopeSource {
    Model,
    Runtime,
    UserRequest,
    System,
}

const TOOL_CALL_ID_PATTERN: &str = "^tx_[0-9]+_[0-9a-f]{4}$";
const TOOL_NAME_PATTERN: &str = r"^([a-z][a-z0-9_-]*|mcp\.[a-z][a-z0-9_-]*\.[a-z][a-z0-9_-]*)$";

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[schemars(deny_unknown_fields)]
pub enum RuntimeSignal {
    PulseStart {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<String>,
    },
    TranscriptLine {
        line: String,
    },
    TranscriptBlockStart {
        index: usize,
        block: StreamBlock,
    },
    TranscriptBlockDelta {
        index: usize,
        delta: String,
    },
    TranscriptBlockComplete {
        index: usize,
    },

    ToolCallStatusUpdated {
        #[schemars(extend("pattern" = TOOL_CALL_ID_PATTERN))]
        tool_call_id: String,
        status: ToolStatus,
    },

    TranscriptBlockPhaseUpdated {
        index: usize,
        phase: AssistantPhase,
        streaming: bool,
    },
    ToolCallStarted {
        #[schemars(extend("pattern" = TOOL_CALL_ID_PATTERN))]
        tool_call_id: String,
        #[schemars(extend("pattern" = TOOL_NAME_PATTERN))]
        tool_name: String,
        #[schemars(with = "std::collections::BTreeMap<String, serde_json::Value>")]
        arguments: serde_json::Value,
        status: ToolStatus,
        #[schemars(extend("format" = "date-time"))]
        started_at: String,
    },
    ToolCallArgumentsDelta {
        #[schemars(extend("pattern" = TOOL_CALL_ID_PATTERN))]
        tool_call_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("pattern" = TOOL_NAME_PATTERN))]
        tool_name: Option<String>,
        delta: String,
        status: ToolStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arguments: Option<serde_json::Value>,
        #[serde(default)]
        invalid_json: bool,
    },
    ToolCallCompleted {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
        #[schemars(extend("pattern" = TOOL_CALL_ID_PATTERN))]
        tool_call_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("pattern" = TOOL_NAME_PATTERN))]
        tool_name: Option<String>,
        #[schemars(extend("const" = "complete"))]
        status: ToolStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("format" = "date-time"))]
        started_at: Option<String>,
        #[schemars(extend("format" = "date-time"))]
        completed_at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        output: String,
    },
    ToolCallFailed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
        #[schemars(extend("pattern" = TOOL_CALL_ID_PATTERN))]
        tool_call_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("pattern" = TOOL_NAME_PATTERN))]
        tool_name: Option<String>,
        #[schemars(extend("const" = "error"))]
        status: ToolStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(extend("format" = "date-time"))]
        started_at: Option<String>,
        #[schemars(extend("format" = "date-time"))]
        completed_at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        output: String,
    },
    ApprovalRequest {
        #[schemars(extend("minLength" = 1))]
        capability: String,
        #[schemars(extend("enum" = ["once", "session"]))]
        scope: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_name: Option<String>,
    },
    ApprovalResolved {
        #[schemars(extend("minLength" = 1))]
        capability: String,
        #[schemars(extend("enum" = ["once", "session"]))]
        scope: String,
        approved: bool,
    },
    ValidationResult {
        passed: bool,
        outputs: Vec<ValidationOutputEnvelope>,
    },
    ServerMetadata {
        metadata: Box<StreamChunkMetadata>,
    },
    UsageUpdated {
        usage: TokenUsageEnvelope,
    },
    PulseEnd {
        #[schemars(extend("enum" = ["completed","failed","cancelled"]))]
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<TokenUsageEnvelope>,
        #[schemars(extend("items" = {"type":"string","minLength":1}))]
        changed_files: Vec<String>,
    },
    Error {
        #[schemars(extend("minLength" = 1))]
        code: String,
        #[schemars(extend("minLength" = 1))]
        message: String,
        recoverable: bool,
    },
    MaxTurnsReached {
        #[schemars(extend("minimum" = 1))]
        max_turns: u32,
    },
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(extend("$id" = "https://vexcoder.com/schemas/runtime_request_v1.json"))]
pub enum RuntimeRequest {
    SubmitInput {
        #[schemars(length(min = 1))]
        request_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_id: Option<String>,
        #[schemars(length(min = 1))]
        input: String,
    },
    Interrupt {
        #[schemars(length(min = 1))]
        request_id: String,
        #[schemars(length(min = 1))]
        task_id: String,
    },
    ApproveCapability {
        #[schemars(length(min = 1))]
        request_id: String,
        #[schemars(length(min = 1))]
        task_id: String,
        #[schemars(length(min = 1))]
        capability: String,
        #[schemars(extend("enum" = ["once", "session"]))]
        scope: String,
    },
    DenyCapability {
        #[schemars(length(min = 1))]
        request_id: String,
        #[schemars(length(min = 1))]
        task_id: String,
        #[schemars(length(min = 1))]
        capability: String,
    },
}

impl RuntimeRequest {
    pub fn request_id(&self) -> &str {
        match self {
            RuntimeRequest::SubmitInput { request_id, .. }
            | RuntimeRequest::Interrupt { request_id, .. }
            | RuntimeRequest::ApproveCapability { request_id, .. }
            | RuntimeRequest::DenyCapability { request_id, .. } => request_id,
        }
    }
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[schemars(deny_unknown_fields)]
pub struct ValidationOutputEnvelope {
    #[schemars(extend("minLength" = 1))]
    pub label: String,
    pub exit_code: i32,
    pub stdout_tail: String,
    pub stderr_tail: String,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[schemars(deny_unknown_fields)]
pub struct TokenUsageEnvelope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens_details: Option<crate::types::PromptTokenDetails>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_tokens_details: Option<crate::types::CompletionTokenDetails>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_search_requests: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_cache: Option<crate::types::PrefixCacheStats>,

    pub input: u64,
    pub output: u64,
    #[serde(default)]
    pub estimated: bool,
    #[serde(default)]
    pub cache_creation_input: u64,
    #[serde(default)]
    pub cache_read_input: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PulseEndContext {
    pub usage: Option<TokenUsageEnvelope>,
    pub changed_files: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DerivedBatchRecords {
    pub pulses: Vec<TurnEvidenceRecord>,
    pub summary: Option<SummaryRecord>,
    pub max_turns_reached: bool,
}

pub type ToolCallId = String;

pub fn generate_tool_call_id(counter: &AtomicU32, entropy: u16) -> Result<ToolCallId, OrderError> {
    let mut current = counter.load(Ordering::SeqCst);
    loop {
        let next = current.checked_add(1).ok_or(OrderError::Exhausted)?;
        match counter.compare_exchange_weak(current, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return Ok(format!("tx_{next}_{entropy:04x}")),
            Err(observed) => current = observed,
        }
    }
}

pub struct RuntimeEnvelopeNormalizer {
    task_id: String,
    pulse: u32,
    next_seq: u64,
    pending_tool_calls: IndexMap<String, PendingToolCall>,
    pending_tool_call_contexts: HashMap<ToolCallId, PendingToolCallContext>,
    streaming_tool_call_blocks: HashMap<usize, ToolCallId>,
    block_sources: HashMap<usize, RuntimeEnvelopeSource>,
    turn_changed_files: BTreeSet<String>,
    tool_id_counter: AtomicU32,
    open_final_text_block: Option<usize>,
    next_synthetic_block_index: usize,
    published_blocks: HashMap<usize, Option<usize>>,
    public_tool_blocks: HashMap<usize, ToolCallId>,
    publication: Option<crate::api::stream::EnvelopeCursor>,
    delta_accumulator: Option<Arc<DeltaAccumulator>>,
    protocol_ingress: ProtocolIngressState,
}

impl RuntimeEnvelopeNormalizer {
    pub fn new(task_id: impl Into<String>) -> Self {
        Self::new_inner(task_id.into(), None)
    }

    pub fn new_with_delta_accumulator(
        task_id: impl Into<String>,
        delta_accumulator: Arc<DeltaAccumulator>,
    ) -> Self {
        Self::new_inner(task_id.into(), Some(delta_accumulator))
    }

    pub fn delta_accumulator(&self) -> Option<Arc<DeltaAccumulator>> {
        self.delta_accumulator.clone()
    }

    fn new_inner(task_id: String, delta_accumulator: Option<Arc<DeltaAccumulator>>) -> Self {
        Self {
            task_id,
            pulse: 0,
            next_seq: 1,
            pending_tool_calls: IndexMap::new(),
            pending_tool_call_contexts: HashMap::new(),
            streaming_tool_call_blocks: HashMap::new(),
            block_sources: HashMap::new(),
            turn_changed_files: BTreeSet::new(),
            tool_id_counter: AtomicU32::new(0),
            open_final_text_block: None,
            next_synthetic_block_index: 0,
            published_blocks: HashMap::new(),
            public_tool_blocks: HashMap::new(),
            publication: delta_accumulator.as_ref().map(|_| Default::default()),
            delta_accumulator,
            protocol_ingress: ProtocolIngressState::default(),
        }
    }

    pub fn start_pulse(
        &mut self,
        pulse: u32,
        input: Option<String>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        let previous = (self.pulse, self.next_seq);
        self.next_seq = 1;
        self.pulse = pulse;
        let start = match self.next_envelope(RuntimeSignal::PulseStart { input }) {
            Ok(start) => start,
            Err(error) => {
                (self.pulse, self.next_seq) = previous;
                return Err(error);
            }
        };

        self.pending_tool_calls.clear();
        self.pending_tool_call_contexts.clear();
        self.streaming_tool_call_blocks.clear();
        self.public_tool_blocks.clear();
        self.block_sources.clear();
        self.turn_changed_files.clear();
        self.open_final_text_block = None;
        self.next_synthetic_block_index = 0;
        self.published_blocks.clear();
        self.protocol_ingress = ProtocolIngressState::default();

        Ok(start)
    }

    fn provider_annotation(
        &mut self,
        kind: &str,
        value: Option<serde_json::Value>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        let value =
            value.filter(|v| v.to_string().len() <= 4096 && !crate::tool_evidence::restricted(v));
        let omission_reason = value
            .is_none()
            .then(|| "restricted or over budget".to_string());
        self.emit_signal(RuntimeSignal::ServerMetadata {
            metadata: Box::new(StreamChunkMetadata {
                provider_annotation: Some(vexcoder_api_types::ProviderAnnotation {
                    kind: kind.into(),
                    value,
                    omission_reason,
                }),
                ..Default::default()
            }),
        })
    }

    fn provider_result(
        &mut self,
        id: &str,
        content: serde_json::Value,
        failed: bool,
        web: bool,
    ) -> Result<RuntimeEnvelope, OrderError> {
        use crate::tool_evidence::{Evidence, Outcome, Part, Source};
        let failed = failed || content["type"] == "web_search_tool_result_error";
        let mut evidence = Evidence::new(
            if web {
                Source::WebSearch
            } else {
                Source::ServerTool
            },
            if failed {
                Outcome::ToolError
            } else {
                Outcome::Success
            },
        );
        evidence.provider_id = Some(id.into());
        if let Some(name) = self.protocol_ingress.server_names.remove(id) {
            evidence
                .annotations
                .insert("server_tool".into(), name.into());
        }
        if let Some(text) = content.as_str() {
            evidence.parts.push(Part::Text { text: text.into() });
        } else if web && content.is_array() {
            evidence.citations = content.as_array().unwrap().clone();
        } else {
            evidence.structured = Some(content);
        }
        let evidence = evidence.bound();
        // A remote server result is private provider evidence. It has no
        // local dispatch and must never authorize an orphan public result.
        if !self.pending_tool_calls.contains_key(id) && self.publication.is_none() {
            let tool_call_id = self.generate_tool_call_id()?;
            let output = evidence.projection();
            let completed_at = UtcTimestamp::now().wire_millis();
            let evidence = Some(Box::new(evidence));
            return self.emit_signal(if failed {
                RuntimeSignal::ToolCallFailed {
                    tool_call_id,
                    tool_name: None,
                    status: ToolStatus::Error,
                    started_at: None,
                    completed_at,
                    duration_ms: None,
                    output,
                    evidence,
                }
            } else {
                RuntimeSignal::ToolCallCompleted {
                    tool_call_id,
                    tool_name: None,
                    status: ToolStatus::Complete,
                    started_at: None,
                    completed_at,
                    duration_ms: None,
                    output,
                    evidence,
                }
            });
        }
        self.record_tool_result(id, evidence.projection(), failed, Some(Box::new(evidence)))
    }

    pub fn normalize_content_block(
        &mut self,
        block: &ContentBlock,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        Ok(match block {
            ContentBlock::ToolUse {
                id, name, input, ..
            } => {
                let envelope = self.record_tool_call(id.clone(), name.clone(), input.clone())?;
                vec![envelope]
            }
            ContentBlock::ServerToolUse { id, name, .. } => {
                self.protocol_ingress
                    .server_names
                    .insert(id.clone(), name.clone());
                Vec::new()
            }
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => vec![self.provider_result(
                tool_use_id,
                serde_json::Value::String(content.clone()),
                *is_error,
                false,
            )?],
            ContentBlock::Text { .. }
            | ContentBlock::Thinking { .. }
            | ContentBlock::ThinkingData { .. } => Vec::new(),
            ContentBlock::WebSearchToolResult {
                tool_use_id,
                content,
            } => vec![self.provider_result(tool_use_id, content.clone(), false, true)?],
        })
    }

    pub fn normalize_stream_block(
        &mut self,
        block: &StreamBlock,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        Ok(match block {
            StreamBlock::ToolCall {
                id, name, input, ..
            } => vec![self.record_tool_call(id.clone(), name.clone(), input.clone())?],
            StreamBlock::ToolResult {
                evidence,
                tool_call_id,
                output,
                is_error,
            } => vec![self.record_tool_result(
                tool_call_id,
                output.clone(),
                *is_error,
                evidence.clone(),
            )?],
            StreamBlock::Thinking { .. } | StreamBlock::FinalText { .. } => Vec::new(),
        })
    }

    pub fn normalize_tool_call_array(
        &mut self,
        tool_call_value: &serde_json::Value,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let items = match tool_call_value {
            serde_json::Value::Array(items) => items.as_slice(),
            serde_json::Value::Object(_) => std::slice::from_ref(tool_call_value),
            _ => return Err(OrderError::Correlation),
        };
        self.reserve(items.len().checked_mul(2).ok_or(OrderError::Exhausted)?)?;
        items
            .iter()
            .map(|item| self.normalize_grammar_tool_call(item))
            .collect()
    }

    // Each pending call and open block still needs one closing event. Keep
    // two more usable positions for a terminal error and its pulse end.
    fn reserve(&self, events: usize) -> Result<(), OrderError> {
        let mut end = self.next_seq;
        for n in [
            events,
            self.block_sources.len(),
            self.pending_tool_calls.len(),
            2,
        ] {
            end = end.checked_add(n as u64).ok_or(OrderError::Exhausted)?;
        }
        Ok(())
    }

    pub fn normalize_ui_update(
        &mut self,
        update: &UiUpdate,
        turn_end: Option<PulseEndContext>,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let needed = match update {
            UiUpdate::StreamBlockStart {
                block: StreamBlock::ToolCall { .. },
                ..
            } => 4,
            UiUpdate::StreamBlockStart { .. } => 2,
            UiUpdate::StreamDelta(_) if self.open_final_text_block.is_none() => 3,
            UiUpdate::StreamBlockDelta { index, .. }
                if self.streaming_tool_call_blocks.contains_key(index) =>
            {
                2
            }
            UiUpdate::StreamBlockComplete { .. }
            | UiUpdate::PulseComplete
            | UiUpdate::PulseCancelled
            | UiUpdate::PulseLimitReached { .. }
            | UiUpdate::StreamError { .. }
            | UiUpdate::Error(_) => 0,
            _ => 1,
        };
        if needed > 0 {
            self.reserve(needed)?;
        }
        Ok(match update {
            UiUpdate::TranscriptLine(line) => {
                let mut envelopes = self.close_open_final_text_block()?;
                envelopes.push(
                    self.next_envelope(RuntimeSignal::TranscriptLine { line: line.clone() })?,
                );
                envelopes
            }
            UiUpdate::StreamDelta(text) => {
                let (index, block_start) = self.ensure_open_final_text_block()?;
                let mut envelopes = block_start.into_iter().collect::<Vec<_>>();
                envelopes.push(self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockDelta {
                        index,
                        delta: text.clone(),
                    },
                    None,
                    None,
                    self.block_sources.get(&index).cloned(),
                )?);
                envelopes
            }
            UiUpdate::StreamBlockStart { index, block } => {
                let mut envelopes = self.close_open_final_text_block()?;
                let source = source_for_stream_block(block);
                let block_source = source.clone();
                envelopes.push(self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockStart {
                        index: *index,
                        block: block.clone(),
                    },
                    None,
                    None,
                    Some(source),
                )?);
                self.block_sources.insert(*index, block_source);
                envelopes.extend(self.normalize_stream_block(block)?);
                if let StreamBlock::ToolCall { id, .. } = block
                    && let Some(pending) = self.pending_tool_calls.get(id)
                {
                    self.streaming_tool_call_blocks
                        .insert(*index, pending.runtime_id.clone());
                }
                envelopes
            }
            UiUpdate::StreamBlockDelta { index, delta } => {
                let mut envelopes = Vec::new();

                envelopes.push(self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockDelta {
                        index: *index,
                        delta: delta.clone(),
                    },
                    None,
                    None,
                    self.block_sources.get(index).cloned(),
                )?);
                if let Some(runtime_id) = self.streaming_tool_call_blocks.get(index).cloned() {
                    envelopes.push(self.record_tool_call_arguments_delta(&runtime_id, delta)?);
                }
                envelopes
            }
            UiUpdate::StreamBlockComplete { index } => {
                let frame = self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockComplete { index: *index },
                    None,
                    None,
                    self.block_sources.get(index).cloned(),
                )?;
                if let Some(runtime_id) = self.streaming_tool_call_blocks.remove(index) {
                    self.finish_tool_accumulator(&runtime_id);
                }
                self.block_sources.remove(index);
                vec![frame]
            }
            UiUpdate::PulseComplete => return self.complete_turn(turn_end.unwrap_or_default()),
            UiUpdate::PulseCancelled => return self.emit_cancelled(turn_end.unwrap_or_default()),
            UiUpdate::PulseLimitReached { max_turns } => {
                return self.emit_max_turns_reached(*max_turns, turn_end.unwrap_or_default());
            }
            UiUpdate::StreamError { code, message } => {
                return self.emit_error(
                    code.clone(),
                    message.clone(),
                    false,
                    turn_end.unwrap_or_default(),
                );
            }
            UiUpdate::Error(message) => {
                return self.emit_error(
                    "runtime_error".to_string(),
                    message.clone(),
                    false,
                    turn_end.unwrap_or_default(),
                );
            }
            UiUpdate::ToolApprovalRequest(request) => {
                let mut envelopes = self.close_open_final_text_block()?;
                envelopes.push(self.next_envelope(approval_request_signal(request))?);
                envelopes
            }
            UiUpdate::ServerMetadata(metadata) => {
                vec![self.next_envelope(RuntimeSignal::ServerMetadata {
                    metadata: Box::new((**metadata).clone()),
                })?]
            }
            UiUpdate::CommandSessionStarted { .. }
            | UiUpdate::CommandSessionAttached { .. }
            | UiUpdate::CommandSessionFinished { .. }
            | UiUpdate::ToolCallArgumentsUpdated { .. }
            | UiUpdate::EditLoopComplete { .. }
            | UiUpdate::ContextCompacted { .. } => Vec::new(),
        })
    }

    pub(crate) fn approval(
        &mut self,
        signal: RuntimeSignal,
        request_id: String,
        call_id: Option<&str>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.reserve(1)?;
        let parent = match call_id {
            None => None,
            Some(id) => {
                let call = self
                    .pending_tool_calls
                    .get(id)
                    .ok_or(OrderError::Correlation)?;
                if !matches!(&signal,RuntimeSignal::ApprovalRequest{tool_name:Some(name),..} if name==&call.name)
                {
                    return Err(OrderError::Correlation);
                }
                Some(call.start_frame_id.clone())
            }
        };
        self.next_envelope_with_context(signal, Some(request_id), parent)
    }

    pub fn normalize_runtime_request(
        &mut self,
        request: &RuntimeRequest,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let Some(signal) = approval_resolution_signal(request) else {
            return Ok(Vec::new());
        };
        self.reserve(1)?;
        Ok(vec![self.next_envelope_with_context(
            signal,
            Some(request.request_id().to_owned()),
            None,
        )?])
    }

    pub(crate) fn approval_reply(
        &self,
        signal: RuntimeSignal,
        request_id: &str,
        parent: &str,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.reserve(1)?;
        let event = self.preview_at(
            self.next_seq,
            signal,
            Some(request_id.to_owned()),
            Some(parent.to_owned()),
            None,
        )?;
        if let Some(mut cursor) = self.publication.clone() {
            cursor.accept(&event).map_err(|_| OrderError::Correlation)?;
        }
        Ok(event)
    }

    pub fn emit_error(
        &mut self,
        code: String,
        message: String,
        recoverable: bool,
        turn_end: PulseEndContext,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let mut frames = if recoverable {
            self.reserve(1)?;
            self.close_open_final_text_block()?
        } else {
            self.close_pending()?
        };
        frames.push(self.next_envelope(RuntimeSignal::Error {
            code,
            message,
            recoverable,
        })?);
        if !recoverable {
            frames.push(self.end("failed", turn_end)?);
        }
        Ok(frames)
    }

    pub fn emit_max_turns_reached(
        &mut self,
        max_turns: u32,
        turn_end: PulseEndContext,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let mut frames = self.close_pending()?;
        frames.push(self.next_envelope(RuntimeSignal::MaxTurnsReached { max_turns })?);
        frames.push(self.end("failed", turn_end)?);
        Ok(frames)
    }

    pub fn emit_cancelled(
        &mut self,
        turn_end: PulseEndContext,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        self.finish_turn_with_status("cancelled", turn_end)
    }

    pub fn emit_signal(&mut self, signal: RuntimeSignal) -> Result<RuntimeEnvelope, OrderError> {
        self.reserve(1)?;
        self.next_envelope(signal)
    }

    fn complete_turn(
        &mut self,
        turn_end: PulseEndContext,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        self.finish_turn_with_status("completed", turn_end)
    }

    fn close_pending(&mut self) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        self.reserve(0)?;
        let mut frames = self.close_open_final_text_block()?;
        if self.publication.is_some() {
            let mut indices: Vec<_> = self.block_sources.keys().copied().collect();
            indices.sort_unstable();
            for index in indices {
                frames.extend(
                    self.normalize_ui_update(&UiUpdate::StreamBlockComplete { index }, None)?,
                );
            }
            while let Some((key, _)) = self.pending_tool_calls.first() {
                let key = key.clone();
                frames.push(self.record_tool_result(
                    &key,
                    "Call ended without a result".into(),
                    true,
                    None,
                )?);
            }
        }
        self.finish_pending_tool_accumulations();
        self.pending_tool_calls.clear();
        self.pending_tool_call_contexts.clear();
        self.streaming_tool_call_blocks.clear();
        self.public_tool_blocks.clear();
        self.block_sources.clear();
        Ok(frames)
    }

    fn end(
        &mut self,
        status: &str,
        turn_end: PulseEndContext,
    ) -> Result<RuntimeEnvelope, OrderError> {
        let changed_files = self.resolve_changed_files(turn_end.changed_files);
        self.next_envelope(RuntimeSignal::PulseEnd {
            status: status.into(),
            usage: turn_end.usage,
            changed_files,
        })
    }

    fn finish_turn_with_status(
        &mut self,
        status: &str,
        turn_end: PulseEndContext,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let mut frames = self.close_pending()?;
        frames.push(self.end(status, turn_end)?);
        Ok(frames)
    }

    fn ensure_open_final_text_block(
        &mut self,
    ) -> Result<(usize, Option<RuntimeEnvelope>), OrderError> {
        if let Some(index) = self.open_final_text_block {
            return Ok((index, None));
        }
        let index = self.next_synthetic_block_index;
        let next = index.checked_add(1).ok_or(OrderError::Exhausted)?;
        let start = self.next_envelope_with_source(
            RuntimeSignal::TranscriptBlockStart {
                index,
                block: StreamBlock::FinalText {
                    content: String::new(),
                },
            },
            None,
            None,
            Some(RuntimeEnvelopeSource::Model),
        )?;
        self.next_synthetic_block_index = next;
        self.open_final_text_block = Some(index);
        self.block_sources
            .insert(index, RuntimeEnvelopeSource::Model);
        Ok((index, Some(start)))
    }

    fn close_open_final_text_block(&mut self) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let Some(index) = self.open_final_text_block else {
            return Ok(Vec::new());
        };
        let source = self.block_sources.get(&index).cloned();
        let frame = self.next_envelope_with_source(
            RuntimeSignal::TranscriptBlockComplete { index },
            None,
            None,
            source,
        )?;
        self.open_final_text_block = None;
        self.block_sources.remove(&index);
        Ok(vec![frame])
    }

    fn next_envelope(&mut self, signal: RuntimeSignal) -> Result<RuntimeEnvelope, OrderError> {
        self.next_envelope_with_context(signal, None, None)
    }

    fn next_envelope_with_context(
        &mut self,
        signal: RuntimeSignal,
        request_id: Option<String>,
        parent_frame_id: Option<String>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.next_envelope_with_source(signal, request_id, parent_frame_id, None)
    }

    fn next_envelope_with_source(
        &mut self,
        signal: RuntimeSignal,
        request_id: Option<String>,
        parent_frame_id: Option<String>,
        source: Option<RuntimeEnvelopeSource>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        let seq = self.next_seq;
        let envelope = self.preview_at(seq, signal, request_id, parent_frame_id, source)?;
        self.commit_preview(envelope)
    }

    pub(crate) fn commit_preview(
        &mut self,
        mut envelope: RuntimeEnvelope,
    ) -> Result<RuntimeEnvelope, OrderError> {
        if envelope.seq != self.next_seq
            || envelope.pulse != self.pulse
            || envelope.task_id != self.task_id
        {
            return Err(OrderError::Correlation);
        }
        let next = self.next_seq.checked_add(1).ok_or(OrderError::Exhausted)?;
        if let Some(cursor) = self.publication.as_mut() {
            envelope.emitted_at = UtcTimestamp::now().wire_millis();
            cursor
                .accept(&envelope)
                .map_err(|_| OrderError::Correlation)?;
        }
        self.next_seq = next;
        Ok(envelope)
    }

    fn preview_at(
        &self,
        seq: u64,
        signal: RuntimeSignal,
        request_id: Option<String>,
        parent_frame_id: Option<String>,
        source: Option<RuntimeEnvelopeSource>,
    ) -> Result<RuntimeEnvelope, OrderError> {
        let mut envelope = RuntimeEnvelope {
            version: 1,
            task_id: self.task_id.clone(),
            pulse: self.pulse,
            seq,
            frame_id: format!("evt:{}:{}:{seq}", self.task_id, self.pulse),
            emitted_at: UtcTimestamp::now().wire_millis(),
            source: source.unwrap_or_else(|| source_for_signal(&signal)),
            request_id,
            parent_frame_id,
            signal,
            call_origin: None,
            recovery: None,
        };
        if self.publication.is_some() {
            if let RuntimeSignal::PulseStart { input: Some(text) }
            | RuntimeSignal::Error { message: text, .. } = &mut envelope.signal
            {
                publication::shorten(text);
            }
            let value = serde_json::to_value(&envelope).map_err(|_| OrderError::InvalidFrame)?;
            crate::wire::validate(&value).map_err(|_| OrderError::InvalidFrame)?;
            let bytes = serde_json::to_vec(&value).map_err(|_| OrderError::InvalidFrame)?;
            if bytes.len() > crate::wire::MAX_FRAME_BYTES {
                return Err(OrderError::InvalidFrame);
            }
        }
        Ok(envelope)
    }
}

pub fn approval_resolution_signal(request: &RuntimeRequest) -> Option<RuntimeSignal> {
    match request {
        RuntimeRequest::ApproveCapability {
            capability, scope, ..
        } => Some(RuntimeSignal::ApprovalResolved {
            capability: capability.clone(),
            scope: scope.clone(),
            approved: true,
        }),
        RuntimeRequest::DenyCapability { capability, .. } => {
            Some(RuntimeSignal::ApprovalResolved {
                capability: capability.clone(),
                scope: "once".to_string(),
                approved: false,
            })
        }
        RuntimeRequest::SubmitInput { .. } | RuntimeRequest::Interrupt { .. } => None,
    }
}

pub(crate) const VERIFICATION_NOT_RUN: &str = "verification_not_run";

pub fn derive_batch_records(
    envelopes: &[RuntimeEnvelope],
    instructions_path: Option<String>,
) -> DerivedBatchRecords {
    let mut pulses = Vec::new();
    let mut current_turn: Option<DerivedTurnState> = None;
    let mut task_id = None;
    let mut last_status = None;
    let mut all_changed_files = BTreeSet::new();
    let mut max_turns_reached = false;

    for envelope in envelopes {
        let task = task_id.get_or_insert_with(|| envelope.task_id.clone());
        if *task != envelope.task_id {
            continue;
        }
        match &envelope.signal {
            RuntimeSignal::PulseStart { input } => {
                if let Some(state) = current_turn.take() {
                    pulses.push(state.into_record(instructions_path.clone()));
                }
                current_turn = Some(DerivedTurnState {
                    pulse: envelope.pulse as usize,
                    input: input.clone().unwrap_or_default(),
                    ..DerivedTurnState::default()
                });
            }
            RuntimeSignal::TranscriptBlockStart { index, block } => {
                if let Some(state) = current_turn.as_mut()
                    && let StreamBlock::FinalText { content } = block
                {
                    state.start_final_text_block(*index, content.clone());
                }
            }
            RuntimeSignal::TranscriptBlockDelta { index, delta } => {
                if let Some(state) = current_turn.as_mut() {
                    state.append_final_text_delta(*index, delta);
                }
            }
            RuntimeSignal::TranscriptBlockComplete { index } => {
                if let Some(state) = current_turn.as_mut() {
                    state.complete_final_text_block(*index);
                }
            }
            RuntimeSignal::ToolCallCompleted {
                tool_name, status, ..
            } => {
                if let Some(state) = current_turn.as_mut()
                    && let Some(name) = tool_name
                    && let Some(evidence) =
                        command_evidence_from_tool_result(name, *status == ToolStatus::Error)
                {
                    state.command_history.push(evidence);
                }
            }
            RuntimeSignal::ToolCallFailed {
                tool_name, status, ..
            } => {
                if let Some(state) = current_turn.as_mut()
                    && let Some(name) = tool_name
                    && let Some(evidence) =
                        command_evidence_from_tool_result(name, *status == ToolStatus::Error)
                {
                    state.command_history.push(evidence);
                }
            }
            RuntimeSignal::Error {
                code,
                recoverable: false,
                ..
            } => {
                if let Some(state) = current_turn.as_mut()
                    && state.pulse == envelope.pulse as usize
                {
                    state.error_code = Some(code.clone());
                }
            }
            RuntimeSignal::PulseEnd {
                status,
                usage,
                changed_files,
            } => {
                if let Some(mut state) =
                    current_turn.take_if(|s| s.pulse == envelope.pulse as usize)
                {
                    state.changed_files = changed_files.clone();
                    state.tokens = usage
                        .as_ref()
                        .map_or_else(PulseTokens::default, turn_tokens_from_usage);
                    for path in &state.changed_files {
                        all_changed_files.insert(path.clone());
                    }
                    // v1 closes an unverified finish with a failed end.
                    last_status = Some(
                        if status == "failed"
                            && state.error_code.as_deref() == Some(VERIFICATION_NOT_RUN)
                        {
                            super::TaskStatus::FinishedUnverified.to_string()
                        } else {
                            status.clone()
                        },
                    );
                    pulses.push(state.into_record(instructions_path.clone()));
                }
            }
            RuntimeSignal::MaxTurnsReached { .. } => {
                max_turns_reached = true;
            }
            RuntimeSignal::TranscriptLine { .. }
            | RuntimeSignal::ToolCallStarted { .. }
            | RuntimeSignal::ToolCallArgumentsDelta { .. }
            | RuntimeSignal::ToolCallStatusUpdated { .. }
            | RuntimeSignal::TranscriptBlockPhaseUpdated { .. }
            | RuntimeSignal::ServerMetadata { .. }
            | RuntimeSignal::UsageUpdated { .. }
            | RuntimeSignal::ApprovalRequest { .. }
            | RuntimeSignal::ApprovalResolved { .. }
            | RuntimeSignal::ValidationResult { .. }
            | RuntimeSignal::Error { .. } => {}
        }
    }

    if let Some(state) = current_turn.take() {
        for path in &state.changed_files {
            all_changed_files.insert(path.clone());
        }
        pulses.push(state.into_record(instructions_path.clone()));
    }

    let summary = task_id.and_then(|task_id| {
        last_status.map(|status| SummaryRecord {
            summary: true,
            status,
            task_id,
            total_turns: pulses.len(),
            instructions_path,
            changed_files: all_changed_files.into_iter().collect(),
            session_tasks: Vec::new(),
        })
    });

    DerivedBatchRecords {
        pulses,
        summary,
        max_turns_reached,
    }
}

fn source_for_stream_block(block: &StreamBlock) -> RuntimeEnvelopeSource {
    match block {
        StreamBlock::ToolResult { .. } => RuntimeEnvelopeSource::Runtime,
        StreamBlock::Thinking { .. }
        | StreamBlock::ToolCall { .. }
        | StreamBlock::FinalText { .. } => RuntimeEnvelopeSource::Model,
    }
}

fn source_for_signal(signal: &RuntimeSignal) -> RuntimeEnvelopeSource {
    match signal {
        RuntimeSignal::PulseStart { .. } | RuntimeSignal::ApprovalResolved { .. } => {
            RuntimeEnvelopeSource::UserRequest
        }
        RuntimeSignal::TranscriptLine { .. } => RuntimeEnvelopeSource::Runtime,
        RuntimeSignal::TranscriptBlockStart { block, .. } => source_for_stream_block(block),
        RuntimeSignal::TranscriptBlockComplete { .. }
        | RuntimeSignal::ToolCallStarted { .. }
        | RuntimeSignal::ToolCallArgumentsDelta { .. }
        | RuntimeSignal::ServerMetadata { .. }
        | RuntimeSignal::UsageUpdated { .. } => RuntimeEnvelopeSource::Model,

        RuntimeSignal::TranscriptBlockDelta { .. } => RuntimeEnvelopeSource::Runtime,
        RuntimeSignal::ToolCallStatusUpdated { .. }
        | RuntimeSignal::TranscriptBlockPhaseUpdated { .. }
        | RuntimeSignal::ToolCallCompleted { .. }
        | RuntimeSignal::ToolCallFailed { .. }
        | RuntimeSignal::ApprovalRequest { .. }
        | RuntimeSignal::ValidationResult { .. }
        | RuntimeSignal::PulseEnd { .. }
        | RuntimeSignal::Error { .. }
        | RuntimeSignal::MaxTurnsReached { .. } => RuntimeEnvelopeSource::Runtime,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod evidence_tests;
