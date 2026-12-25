use super::UiUpdate;
use super::task_document::PulseOutcome;
use crate::runtime::AssistantPhase;
use crate::runtime::delta_accumulator::DeltaAccumulator;
use crate::runtime::timestamp::UtcTimestamp;
use crate::state::{StreamBlock, ToolStatus};
use crate::types::StreamChunkMetadata;
use crate::usage::PulseTokens;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub(crate) mod counters;
mod derived;
mod protocol_ingress;
mod tool_calls;

pub use self::derived::approval_request_signal;
use self::protocol_ingress::ProtocolIngressState;
pub(crate) use self::protocol_ingress::{UNTYPED_CALL_ID, WRITTEN_CALL_ID};
use self::tool_calls::PendingToolCall;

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
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeEnvelopeSource {
    Model,
    Runtime,
    UserRequest,
    System,
}

/// The second form is the one of older records.
const TOOL_CALL_ID_PATTERN: &str = "^tx_([0-9a-f]{32}|[0-9]+_[0-9a-f]{4})$";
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
    /// Old messages were removed from what the model is told. It comes before the answer to the
    /// first request without them, once for each removal, and never says what was removed.
    HistoryRemoved {
        messages_before: usize,
        messages_after: usize,
        reason: HistoryRemovalReason,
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

/// Why old messages were removed.
#[derive(schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRemovalReason {
    /// The next request would not fit into the window of the model.
    Window,
    /// The user switched compaction on, and its share of the window was reached.
    Compaction,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[schemars(deny_unknown_fields, extend("$id" = "https://vexcoder.com/schemas/runtime_request_v1.json"))]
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

    /// All tokens of the prompt, on every protocol.
    pub input: u64,
    pub output: u64,
    #[serde(default)]
    pub estimated: bool,
    /// The part of `input` that was written to the cache of the server.
    #[serde(default)]
    pub cache_creation_input: u64,
    /// The part of `input` that came from the cache of the server.
    #[serde(default)]
    pub cache_read_input: u64,
}

impl From<PulseTokens> for TokenUsageEnvelope {
    fn from(tokens: PulseTokens) -> Self {
        Self {
            input: tokens.input,
            output: tokens.output,
            estimated: tokens.estimated,
            cache_creation_input: tokens.cache_creation_input_tokens,
            cache_read_input: tokens.cache_read_input_tokens,
            ..Self::default()
        }
    }
}

pub type ToolCallId = String;

pub struct RuntimeEnvelopeNormalizer {
    task_id: String,
    pulse: u32,
    next_seq: u64,
    pending_tool_calls: IndexMap<String, PendingToolCall>,
    streaming_tool_call_blocks: BTreeMap<usize, ToolCallId>,
    block_sources: HashMap<usize, RuntimeEnvelopeSource>,
    /// The event that started each open call.
    call_frames: HashMap<ToolCallId, String>,
    delta_accumulator: Option<Arc<DeltaAccumulator>>,
    protocol_ingress: ProtocolIngressState,
    /// Of the last answer, also after its end.
    pub(crate) counters: counters::Counters,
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
            streaming_tool_call_blocks: BTreeMap::new(),
            block_sources: HashMap::new(),
            call_frames: HashMap::new(),
            delta_accumulator,
            protocol_ingress: ProtocolIngressState::default(),
            counters: Default::default(),
        }
    }

    pub fn start_pulse(&mut self, pulse: u32, input: Option<String>) -> RuntimeEnvelope {
        self.pulse = pulse;

        self.pending_tool_calls.clear();
        self.streaming_tool_call_blocks.clear();
        self.block_sources.clear();
        self.call_frames.clear();
        self.protocol_ingress = ProtocolIngressState::default();

        self.emit_signal(RuntimeSignal::PulseStart { input })
    }

    fn provider_annotation(
        &mut self,
        kind: &str,
        value: Option<serde_json::Value>,
    ) -> RuntimeEnvelope {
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
    ) -> RuntimeEnvelope {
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
        self.record_tool_result(id, evidence.projection(), failed, Some(Box::new(evidence)))
    }

    /// Opens a block of an answer. Its call, if it is one, starts with it.
    fn open_block(&mut self, index: usize, block: StreamBlock) -> Vec<RuntimeEnvelope> {
        let start = block.clone();
        let mut envelopes = vec![self.emit_signal(RuntimeSignal::TranscriptBlockStart {
            index,
            block: start,
        })];
        if let StreamBlock::ToolCall {
            id, name, input, ..
        } = block
        {
            envelopes.push(self.record_tool_call(index, id, name, input));
        }
        envelopes
    }

    fn add_to_block(&mut self, index: usize, delta: String) -> Vec<RuntimeEnvelope> {
        if let Some(runtime_id) = self.streaming_tool_call_blocks.get(&index).cloned() {
            return self.record_argument_fragment(index, &runtime_id, delta);
        }
        vec![self.emit_signal(RuntimeSignal::TranscriptBlockDelta { index, delta })]
    }

    fn close_block(&mut self, index: usize) -> Vec<RuntimeEnvelope> {
        let mut envelopes = Vec::new();
        if let Some(runtime_id) = self.streaming_tool_call_blocks.remove(&index) {
            let (last, broken) = self.close_tool_arguments(&runtime_id);
            envelopes.extend(last);
            if broken {
                envelopes.push(self.emit_protocol_ingress_error(
                    "incomplete_tool_arguments".into(),
                    "Tool arguments did not form an object".into(),
                ));
            }
        }
        envelopes.push(self.emit_signal(RuntimeSignal::TranscriptBlockComplete { index }));
        envelopes
    }

    /// Closes a block that the provider left open. Nothing says that its call was complete,
    /// whatever its arguments look like, so the error comes before them.
    fn close_abandoned_block(&mut self, index: usize) -> Vec<RuntimeEnvelope> {
        let mut envelopes = Vec::new();
        if let Some(runtime_id) = self.streaming_tool_call_blocks.remove(&index) {
            envelopes.push(self.emit_signal(RuntimeSignal::Error {
                code: "incomplete_tool_arguments".into(),
                message: "The block of a tool call did not close".into(),
                recoverable: false,
            }));
            envelopes.extend(self.close_tool_arguments(&runtime_id).0);
        }
        envelopes.push(self.emit_signal(RuntimeSignal::TranscriptBlockComplete { index }));
        envelopes
    }

    /// Numbers and wraps what the runtime sent. The signals stay as they are.
    pub fn wrap_update(&mut self, update: &UiUpdate) -> Vec<RuntimeEnvelope> {
        let signal = match update {
            // The local API does not show what the server says about itself.
            UiUpdate::Signal(signal)
                if matches!(**signal, RuntimeSignal::ServerMetadata { .. }) =>
            {
                return Vec::new();
            }
            UiUpdate::Signal(signal) => (**signal).clone(),
            UiUpdate::ToolApprovalRequest(request) => approval_request_signal(request),
            UiUpdate::PulseComplete {
                outcome,
                tokens,
                changed_files,
            } => RuntimeSignal::PulseEnd {
                status: match outcome {
                    PulseOutcome::Cancelled => "cancelled",
                    PulseOutcome::Failed { .. } | PulseOutcome::MaxTurnsReached => "failed",
                    PulseOutcome::Completed => "completed",
                }
                .to_string(),
                usage: (!tokens.is_zero()).then(|| (*tokens).into()),
                changed_files: changed_files.clone(),
            },
            UiUpdate::Error(error) => {
                let error = error.clone();
                return self.emit_error(error.code, error.message, error.changed_files);
            }
            _ => return Vec::new(),
        };
        vec![self.emit_signal(signal)]
    }

    pub fn normalize_runtime_request(&mut self, request: &RuntimeRequest) -> Vec<RuntimeEnvelope> {
        approval_resolution_signal(request)
            .map(|signal| vec![self.next_envelope(signal, Some(request.request_id().to_string()))])
            .unwrap_or_default()
    }

    /// The end of a pulse that failed.
    pub fn emit_error(
        &mut self,
        code: String,
        message: String,
        changed_files: Vec<String>,
    ) -> Vec<RuntimeEnvelope> {
        let failed = RuntimeSignal::Error {
            code,
            message,
            recoverable: false,
        };
        let end = RuntimeSignal::PulseEnd {
            status: "failed".to_string(),
            usage: None,
            changed_files,
        };
        vec![self.emit_signal(failed), self.emit_signal(end)]
    }

    pub fn emit_signal(&mut self, signal: RuntimeSignal) -> RuntimeEnvelope {
        self.next_envelope(signal, None)
    }

    fn next_envelope(
        &mut self,
        signal: RuntimeSignal,
        request_id: Option<String>,
    ) -> RuntimeEnvelope {
        let seq = self.next_seq;
        let frame_id = format!("evt:{}:{}:{seq}", self.task_id, self.pulse);
        let source = self.source_of(&signal);
        let parent_frame_id = self.follow_call(&signal, &frame_id);
        self.next_seq = seq.saturating_add(1);
        RuntimeEnvelope {
            version: 1,
            task_id: self.task_id.clone(),
            pulse: self.pulse,
            seq,
            frame_id,
            emitted_at: UtcTimestamp::now().wire_millis(),
            source,
            request_id,
            parent_frame_id,
            signal,
        }
    }

    /// A block has one source from its start to its end.
    fn source_of(&mut self, signal: &RuntimeSignal) -> RuntimeEnvelopeSource {
        let source = source_for_signal(signal);
        match signal {
            RuntimeSignal::TranscriptBlockStart { index, .. } => {
                self.block_sources.insert(*index, source.clone());
                source
            }
            RuntimeSignal::TranscriptBlockDelta { index, .. } => {
                self.block_sources.get(index).cloned().unwrap_or(source)
            }
            RuntimeSignal::TranscriptBlockComplete { index } => {
                self.block_sources.remove(index).unwrap_or(source)
            }
            _ => source,
        }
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

        RuntimeSignal::TranscriptBlockDelta { .. } | RuntimeSignal::HistoryRemoved { .. } => {
            RuntimeEnvelopeSource::Runtime
        }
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

#[cfg(test)]
mod answer_tests;

#[cfg(test)]
mod usage_tests;

#[cfg(test)]
mod counters_tests;

#[cfg(test)]
mod argument_tests;
