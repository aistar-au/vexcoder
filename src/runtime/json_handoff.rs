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
use self::tool_calls::{PendingToolCall, PendingToolCallContext, ResultReference};

const SYNTHETIC_FINAL_TEXT_BLOCK_START: usize = 1_000_000;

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

pub fn generate_tool_call_id(counter: &AtomicU32, entropy: u16) -> ToolCallId {
    let count = counter.fetch_add(1, Ordering::SeqCst).saturating_add(1);
    format!("tx_{}_{entropy:04x}", count)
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
            next_synthetic_block_index: SYNTHETIC_FINAL_TEXT_BLOCK_START,
            delta_accumulator,
            protocol_ingress: ProtocolIngressState::default(),
        }
    }

    pub fn start_pulse(&mut self, pulse: u32, input: Option<String>) -> RuntimeEnvelope {
        self.pulse = pulse;

        self.pending_tool_calls.clear();
        self.pending_tool_call_contexts.clear();
        self.streaming_tool_call_blocks.clear();
        self.block_sources.clear();
        self.turn_changed_files.clear();
        self.open_final_text_block = None;
        self.next_synthetic_block_index = SYNTHETIC_FINAL_TEXT_BLOCK_START;
        self.protocol_ingress = ProtocolIngressState::default();

        self.next_envelope(RuntimeSignal::PulseStart { input })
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
        let server_name = self.protocol_ingress.server_names.remove(id);
        let reference = if web || server_name.is_some() {
            ResultReference::Server
        } else {
            ResultReference::Provider(id)
        };
        if let Some(name) = server_name {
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
        self.record_tool_result(
            reference,
            evidence.projection(),
            failed,
            Some(Box::new(evidence)),
        )
    }

    pub fn normalize_content_block(&mut self, block: &ContentBlock) -> Vec<RuntimeEnvelope> {
        match block {
            ContentBlock::ToolUse {
                id, name, input, ..
            } => {
                let envelope = self.record_tool_call(id.clone(), name.clone(), input.clone());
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
            )],
            ContentBlock::Text { .. }
            | ContentBlock::Thinking { .. }
            | ContentBlock::ThinkingData { .. } => Vec::new(),
            ContentBlock::WebSearchToolResult {
                tool_use_id,
                content,
            } => vec![self.provider_result(tool_use_id, content.clone(), false, true)],
        }
    }

    pub fn normalize_stream_block(&mut self, block: &StreamBlock) -> Vec<RuntimeEnvelope> {
        match block {
            StreamBlock::ToolCall {
                id, name, input, ..
            } => vec![self.record_tool_call(id.clone(), name.clone(), input.clone())],
            StreamBlock::ToolResult {
                evidence,
                tool_call_id,
                output,
                is_error,
            } => vec![self.record_tool_result(
                ResultReference::Runtime(tool_call_id),
                output.clone(),
                *is_error,
                evidence.clone(),
            )],
            StreamBlock::Thinking { .. } | StreamBlock::FinalText { .. } => Vec::new(),
        }
    }

    pub fn normalize_tool_call_array(
        &mut self,
        tool_call_value: &serde_json::Value,
    ) -> Vec<RuntimeEnvelope> {
        match tool_call_value {
            serde_json::Value::Array(items) => items
                .iter()
                .filter_map(|item| self.normalize_grammar_tool_call(item))
                .collect(),
            serde_json::Value::Object(_) => self
                .normalize_grammar_tool_call(tool_call_value)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn normalize_ui_update(
        &mut self,
        update: &UiUpdate,
        turn_end: Option<PulseEndContext>,
    ) -> Vec<RuntimeEnvelope> {
        match update {
            UiUpdate::TranscriptLine(line) => {
                let mut envelopes = self.close_open_final_text_block();
                envelopes
                    .push(self.next_envelope(RuntimeSignal::TranscriptLine { line: line.clone() }));
                envelopes
            }
            UiUpdate::StreamDelta(text) => {
                let (index, block_start) = self.ensure_open_final_text_block();
                let mut envelopes = block_start.into_iter().collect::<Vec<_>>();
                envelopes.push(self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockDelta {
                        index,
                        delta: text.clone(),
                    },
                    None,
                    None,
                    self.block_sources.get(&index).cloned(),
                ));
                envelopes
            }
            UiUpdate::StreamBlockStart { index, block } => {
                let mut envelopes = self.close_open_final_text_block();
                let source = source_for_stream_block(block);
                self.block_sources.insert(*index, source.clone());
                envelopes.push(self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockStart {
                        index: *index,
                        block: block.clone(),
                    },
                    None,
                    None,
                    Some(source),
                ));
                envelopes.extend(self.normalize_stream_block(block));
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
                ));
                if let Some(runtime_id) = self.streaming_tool_call_blocks.get(index).cloned() {
                    envelopes.push(self.record_tool_call_arguments_delta(&runtime_id, delta));
                }
                envelopes
            }
            UiUpdate::StreamBlockComplete { index } => {
                if let Some(runtime_id) = self.streaming_tool_call_blocks.remove(index) {
                    self.finish_tool_accumulator(&runtime_id);
                }
                let source = self.block_sources.remove(index);
                vec![self.next_envelope_with_source(
                    RuntimeSignal::TranscriptBlockComplete { index: *index },
                    None,
                    None,
                    source,
                )]
            }
            UiUpdate::PulseComplete => self.complete_turn(turn_end.unwrap_or_default()),
            UiUpdate::Error(message) => self.emit_error(
                "runtime_error".to_string(),
                message.clone(),
                false,
                turn_end.unwrap_or_default(),
            ),
            UiUpdate::ToolApprovalRequest(request) => {
                let mut envelopes = self.close_open_final_text_block();
                envelopes.push(self.next_envelope(approval_request_signal(request)));
                envelopes
            }
            UiUpdate::ServerMetadata(metadata) => {
                vec![self.next_envelope(RuntimeSignal::ServerMetadata {
                    metadata: Box::new((**metadata).clone()),
                })]
            }
            UiUpdate::CommandSessionStarted { .. }
            | UiUpdate::CommandSessionAttached { .. }
            | UiUpdate::CommandSessionFinished { .. }
            | UiUpdate::ToolCallArgumentsUpdated { .. }
            | UiUpdate::EditLoopComplete { .. }
            | UiUpdate::ContextCompacted { .. } => Vec::new(),
        }
    }

    pub fn normalize_runtime_request(&mut self, request: &RuntimeRequest) -> Vec<RuntimeEnvelope> {
        approval_resolution_signal(request)
            .map(|signal| {
                vec![self.next_envelope_with_context(
                    signal,
                    Some(request.request_id().to_string()),
                    None,
                )]
            })
            .unwrap_or_default()
    }

    pub fn emit_error(
        &mut self,
        code: String,
        message: String,
        recoverable: bool,
        turn_end: PulseEndContext,
    ) -> Vec<RuntimeEnvelope> {
        let mut envelopes = self.close_open_final_text_block();
        envelopes.push(self.next_envelope(RuntimeSignal::Error {
            code,
            message,
            recoverable,
        }));

        if !recoverable {
            let changed_files = self.resolve_changed_files(turn_end.changed_files);
            self.finish_pending_tool_accumulations();
            self.pending_tool_calls.clear();
            self.pending_tool_call_contexts.clear();
            self.streaming_tool_call_blocks.clear();
            self.block_sources.clear();
            envelopes.push(self.next_envelope(RuntimeSignal::PulseEnd {
                status: "failed".to_string(),
                usage: turn_end.usage,
                changed_files,
            }));
        }

        envelopes
    }

    pub fn emit_max_turns_reached(
        &mut self,
        max_turns: u32,
        turn_end: PulseEndContext,
    ) -> Vec<RuntimeEnvelope> {
        let mut envelopes = self.close_open_final_text_block();
        let changed_files = self.resolve_changed_files(turn_end.changed_files);
        self.finish_pending_tool_accumulations();
        self.pending_tool_calls.clear();
        self.pending_tool_call_contexts.clear();
        self.streaming_tool_call_blocks.clear();
        self.block_sources.clear();
        envelopes.push(self.next_envelope(RuntimeSignal::MaxTurnsReached { max_turns }));
        envelopes.push(self.next_envelope(RuntimeSignal::PulseEnd {
            status: "failed".to_string(),
            usage: turn_end.usage,
            changed_files,
        }));
        envelopes
    }

    pub fn emit_cancelled(&mut self, turn_end: PulseEndContext) -> Vec<RuntimeEnvelope> {
        self.finish_turn_with_status("cancelled", turn_end)
    }

    pub fn emit_signal(&mut self, signal: RuntimeSignal) -> RuntimeEnvelope {
        self.next_envelope(signal)
    }

    fn complete_turn(&mut self, turn_end: PulseEndContext) -> Vec<RuntimeEnvelope> {
        self.finish_turn_with_status("completed", turn_end)
    }

    fn finish_turn_with_status(
        &mut self,
        status: &str,
        turn_end: PulseEndContext,
    ) -> Vec<RuntimeEnvelope> {
        let changed_files = self.resolve_changed_files(turn_end.changed_files);
        self.finish_pending_tool_accumulations();
        let mut envelopes = self.close_open_final_text_block();
        self.pending_tool_calls.clear();
        self.pending_tool_call_contexts.clear();
        self.streaming_tool_call_blocks.clear();
        self.block_sources.clear();
        envelopes.push(self.next_envelope(RuntimeSignal::PulseEnd {
            status: status.to_string(),
            usage: turn_end.usage,
            changed_files,
        }));
        envelopes
    }

    fn ensure_open_final_text_block(&mut self) -> (usize, Option<RuntimeEnvelope>) {
        if let Some(index) = self.open_final_text_block {
            return (index, None);
        }

        let index = self.next_synthetic_block_index;
        self.next_synthetic_block_index = self.next_synthetic_block_index.saturating_add(1);
        self.open_final_text_block = Some(index);
        self.block_sources
            .insert(index, RuntimeEnvelopeSource::Model);

        (
            index,
            Some(self.next_envelope_with_source(
                RuntimeSignal::TranscriptBlockStart {
                    index,
                    block: StreamBlock::FinalText {
                        content: String::new(),
                    },
                },
                None,
                None,
                Some(RuntimeEnvelopeSource::Model),
            )),
        )
    }

    fn close_open_final_text_block(&mut self) -> Vec<RuntimeEnvelope> {
        let Some(index) = self.open_final_text_block.take() else {
            return Vec::new();
        };

        let source = self.block_sources.remove(&index);

        vec![self.next_envelope_with_source(
            RuntimeSignal::TranscriptBlockComplete { index },
            None,
            None,
            source,
        )]
    }

    fn next_envelope(&mut self, signal: RuntimeSignal) -> RuntimeEnvelope {
        self.next_envelope_with_context(signal, None, None)
    }

    fn next_envelope_with_context(
        &mut self,
        signal: RuntimeSignal,
        request_id: Option<String>,
        parent_frame_id: Option<String>,
    ) -> RuntimeEnvelope {
        self.next_envelope_with_source(signal, request_id, parent_frame_id, None)
    }

    fn next_envelope_with_source(
        &mut self,
        signal: RuntimeSignal,
        request_id: Option<String>,
        parent_frame_id: Option<String>,
        source: Option<RuntimeEnvelopeSource>,
    ) -> RuntimeEnvelope {
        let seq = self.next_seq;
        let envelope = RuntimeEnvelope {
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
        };
        self.next_seq = seq.saturating_add(1);
        envelope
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
        task_id.get_or_insert_with(|| envelope.task_id.clone());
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
            RuntimeSignal::PulseEnd {
                status,
                usage,
                changed_files,
            } => {
                if let Some(mut state) = current_turn.take() {
                    state.changed_files = changed_files.clone();
                    state.tokens = usage
                        .as_ref()
                        .map_or_else(PulseTokens::default, turn_tokens_from_usage);
                    for path in &state.changed_files {
                        all_changed_files.insert(path.clone());
                    }
                    last_status = Some(status.clone());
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
