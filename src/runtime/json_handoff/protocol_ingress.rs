use super::TokenUsageEnvelope;
use super::counters::Route;
use super::derived::empty_json_object;
use super::tool_calls::{Added, ArgumentText, MAX_ARGUMENT_BYTES};
use super::{RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal};
use crate::api::stream::chat_compat::{
    ChatCompatChoice, ChatCompatChunk, ChatCompatDelta, ChatCompatFunctionArguments,
    ChatCompatPayload, ChatCompatToolCallDelta,
};
use crate::api::stream::provider::{ProviderDelta, ProviderStreamItem};
use crate::api::stream::{MAX_TOOL_CALL_INDEX, NormalisedChunk, StreamTextNormaliser};
use crate::state::{StreamBlock, ToolStatus};
use crate::types::{ApiUsage, StreamChunkMetadata};
use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute as semconv;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct ProtocolIngressState {
    pub(super) server_names: BTreeMap<String, String>,
    server_indices: BTreeSet<usize>,
    turn_started: bool,

    open_blocks: BTreeSet<usize>,
    usage: Option<TokenUsageEnvelope>,
    /// The last count of the prompt as this protocol counts it.
    prompt_count: Option<PromptCount>,
    chat_compat_message_started: bool,
    tagged_text_normalisers: BTreeMap<usize, StreamTextNormaliser>,
    next_tagged_tool_block_index: usize,

    chat_compat_tool_lifecycles: BTreeMap<usize, PendingChatCompatToolState>,
    has_native_tool_calls: bool,

    chat_compat_stream_terminated: bool,
    /// The provider said why or that the answer ended. A closed connection says neither.
    answer_ended: bool,
    held_tagged_calls: Vec<(String, serde_json::Value, bool)>,
    /// Blocks that repeat a call ID of this answer: block, ID, arguments. They never start.
    repeated_calls: BTreeMap<usize, (String, ArgumentText)>,
}

/// Start of the identifier of every call that the model wrote as text.
pub(crate) const WRITTEN_CALL_ID: &str = "toolu_tagged_";
/// The same for a call whose values were written between tags and have no type of their own.
pub(crate) const UNTYPED_CALL_ID: &str = "toolu_tagged_text_";
const TAGGED_TOOL_BLOCK_START_INDEX: usize = 1;

/// What a protocol means by its count of the prompt.
#[derive(Clone, Copy)]
enum PromptCount {
    /// Chat: all tokens, and the cached ones are among them.
    Whole(u64),
    /// Messages: only the tokens that are in neither of the two cache counters.
    WithoutCache(u64),
}

impl Default for ProtocolIngressState {
    fn default() -> Self {
        Self {
            server_names: Default::default(),
            server_indices: Default::default(),
            turn_started: false,
            open_blocks: BTreeSet::new(),
            usage: None,
            prompt_count: None,
            chat_compat_message_started: false,
            tagged_text_normalisers: BTreeMap::new(),
            next_tagged_tool_block_index: TAGGED_TOOL_BLOCK_START_INDEX,
            chat_compat_tool_lifecycles: BTreeMap::new(),
            has_native_tool_calls: false,
            chat_compat_stream_terminated: false,
            answer_ended: false,
            held_tagged_calls: Vec::new(),
            repeated_calls: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct PendingChatCompatToolState {
    id: String,
    name: String,
    pending_arguments: String,
    materialized_arguments: Option<serde_json::Value>,
    lifecycle: ToolCallLifecycle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ToolCallLifecycle {
    #[default]
    Discovered,
    Opened,
    Closed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ProviderContentBlock {
    Text {
        text: String,
        #[serde(default)]
        citations: Vec<serde_json::Value>,
    },
    ToolUse {
        id: String,
        name: String,
        #[serde(default = "empty_json_object", deserialize_with = "null_is_empty")]
        input: serde_json::Value,
        #[serde(default)]
        metadata: Option<serde_json::Value>,
    },
    ToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: serde_json::Value,
        #[serde(default)]
        is_error: bool,
    },
    Thinking {
        thinking: String,
        #[serde(default)]
        signature: Option<String>,
    },
    ThinkingData {
        data: String,
    },
    ServerToolUse {
        id: String,
        name: String,
        #[serde(default = "empty_json_object")]
        input: serde_json::Value,
    },
    WebSearchToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: serde_json::Value,
    },
}

#[derive(Debug, Clone)]
enum ProviderBlockDelta {
    Text(String),
    /// Shown like text, but never searched for calls.
    Reasoning(String),
    ToolArguments(String),
}

fn provider_block_kind(block: &ProviderContentBlock) -> &'static str {
    match block {
        ProviderContentBlock::Text { .. } => "text",
        ProviderContentBlock::ToolUse { .. } => "tool_use",
        ProviderContentBlock::ToolResult { .. } => "tool_result",
        ProviderContentBlock::Thinking { .. } => "thinking",
        ProviderContentBlock::ThinkingData { .. } => "thinking_data",
        ProviderContentBlock::ServerToolUse { .. } => "server_tool_use",
        ProviderContentBlock::WebSearchToolResult { .. } => "web_search_tool_result",
    }
}

fn provider_delta_kind(delta: &ProviderBlockDelta) -> &'static str {
    match delta {
        ProviderBlockDelta::Text(_) => "text",
        ProviderBlockDelta::Reasoning(_) => "reasoning",
        ProviderBlockDelta::ToolArguments(_) => "tool_arguments",
    }
}

fn annotate_current_tool_span(tool_name: &str, tool_call_id: &str) {
    crate::observability::set_span_attributes(
        &tracing::Span::current(),
        [
            KeyValue::new(semconv::GEN_AI_TOOL_NAME, tool_name.to_string()),
            KeyValue::new(semconv::GEN_AI_TOOL_CALL_ID, tool_call_id.to_string()),
        ],
    );
}

impl RuntimeEnvelopeNormalizer {
    pub(crate) fn finish_protocol_ingress_turn(&mut self) -> Vec<RuntimeEnvelope> {
        if !self.protocol_ingress.turn_started {
            return Vec::new();
        }

        let mut envelopes = self.close_chat_compat_tool_blocks(None);

        let normalisers = std::mem::take(&mut self.protocol_ingress.tagged_text_normalisers);
        for (index, mut normaliser) in normalisers {
            let chunks = normaliser.finish();
            if !chunks.is_empty() {
                envelopes.extend(self.emit_normalised_provider_chunks(index, chunks));
            }
        }

        // Written calls count only when the whole answer holds no native one.
        for (name, input, typed) in std::mem::take(&mut self.protocol_ingress.held_tagged_calls) {
            envelopes.extend(self.emit_tagged_tool_call_from_text(name, input, typed));
        }
        let open_blocks = std::mem::take(&mut self.protocol_ingress.open_blocks);
        for index in open_blocks {
            envelopes.extend(self.close_abandoned_block(index));
        }
        for (_, (id, sent)) in std::mem::take(&mut self.protocol_ingress.repeated_calls) {
            let first = self.pending_tool_calls.get(&id);
            let same = match &sent {
                // The limit was already reported.
                ArgumentText::TooLarge => true,
                sent if sent.is_empty() => {
                    first.is_some_and(|first| first.arguments == empty_json_object())
                }
                sent => first.is_some_and(|first| sent.parse().as_ref() == Some(&first.arguments)),
            };
            if !same {
                envelopes.push(self.emit_protocol_ingress_error(
                    "conflicting_call_id".into(),
                    "Two calls share an ID but not their arguments".into(),
                ));
            }
        }
        if !self.protocol_ingress.answer_ended {
            envelopes.push(self.emit_protocol_ingress_error(
                "incomplete_stream".into(),
                "The connection ended before the answer did".into(),
            ));
        }

        let usage = self.protocol_ingress.usage.take();
        if let Some(usage) = &usage {
            crate::observability::set_span_attributes(
                &tracing::Span::current(),
                [
                    KeyValue::new(
                        semconv::GEN_AI_USAGE_INPUT_TOKENS,
                        i64::try_from(usage.input).unwrap_or(i64::MAX),
                    ),
                    KeyValue::new(
                        semconv::GEN_AI_USAGE_OUTPUT_TOKENS,
                        i64::try_from(usage.output).unwrap_or(i64::MAX),
                    ),
                ],
            );
        }
        envelopes.push(self.emit_signal(RuntimeSignal::PulseEnd {
            status: "completed".to_string(),
            usage,
            changed_files: Vec::new(),
        }));
        self.pending_tool_calls.clear();
        self.block_sources.clear();

        self.protocol_ingress = ProtocolIngressState::default();
        envelopes
    }

    pub(crate) fn normalize_provider_stream_item(
        &mut self,
        item: ProviderStreamItem,
    ) -> Vec<RuntimeEnvelope> {
        match item {
            ProviderStreamItem::MessageStart { message } => {
                let mut envelopes = Vec::new();
                if let Some(usage) = message.usage {
                    envelopes.extend(self.emit_provider_usage(usage));
                }
                let mut metadata = message_start_metadata(message.metadata).unwrap_or_default();
                metadata.response_id = Some(message.id);
                metadata.model = Some(message.model);
                envelopes.extend(self.emit_provider_metadata(metadata));
                envelopes
            }
            ProviderStreamItem::ContentBlockStart {
                index,
                content_block,
            } => match decode_provider_content_block(content_block.clone()) {
                Ok(content_block) => {
                    self.protocol_ingress.has_native_tool_calls |=
                        matches!(content_block, ProviderContentBlock::ToolUse { .. });
                    self.open_provider_stream_block(index, content_block)
                }
                Err(err) => {
                    tracing::warn!(target:"vex::protocol",index,"invalid provider content block");
                    vec![self.emit_signal(RuntimeSignal::Error {
                        code: "provider_content_block_start_decode".to_string(),
                        message: format!(
                            "failed to decode provider content_block_start item at index {index}: {err}"
                        ),
                        recoverable: true,
                    })]
                }
            },
            ProviderStreamItem::ContentBlockDelta { index, .. }
                if self.protocol_ingress.server_indices.contains(&index) =>
            {
                Vec::new()
            }
            ProviderStreamItem::ContentBlockDelta { delta, .. } if delta.signature.is_some() => {
                vec![self.provider_annotation("signature", None)]
            }
            ProviderStreamItem::ContentBlockDelta { delta, .. } if delta.citation.is_some() => {
                vec![self.provider_annotation("citation", delta.citation)]
            }
            ProviderStreamItem::ContentBlockDelta { index, delta } => provider_block_delta(&delta)
                .map(|delta| self.apply_provider_stream_delta(index, delta))
                .unwrap_or_default(),
            ProviderStreamItem::ContentBlockStop { index } => {
                self.protocol_ingress.server_indices.remove(&index);
                self.close_provider_stream_block(index)
            }
            ProviderStreamItem::MessageDelta {
                delta,
                usage,
                timings,
            } => {
                let mut envelopes = Vec::new();
                if let Some(usage) = usage {
                    envelopes.extend(self.emit_provider_usage(usage));
                }
                // Only for the private counters. A strange form of it is no error of the answer.
                let timings = timings.and_then(|timings| serde_json::from_value(timings).ok());
                if let Some(timings) = timings {
                    self.counters.timings(&timings);
                }
                if delta.stop_sequence.is_some()
                    && delta.stop_reason.as_deref() != Some("stop_sequence")
                {
                    envelopes.push(self.emit_protocol_ingress_error(
                        "invalid_stop_sequence".into(),
                        "Stop sequence requires a matching reason".into(),
                    ));
                } else if delta.metadata.is_some() || delta.stop_reason.is_some() {
                    let mut metadata = delta.metadata.unwrap_or_default();
                    self.protocol_ingress.answer_ended |= delta.stop_reason.is_some();
                    metadata.stop_reason = delta.stop_reason;
                    metadata.stop_sequence = delta.stop_sequence;
                    envelopes.extend(self.emit_provider_metadata(metadata));
                }
                envelopes
            }
            ProviderStreamItem::MessageStop => {
                self.protocol_ingress.answer_ended = true;
                Vec::new()
            }
            ProviderStreamItem::Ping | ProviderStreamItem::Unknown => Vec::new(),
            ProviderStreamItem::Error { error } => {
                if error.error_type == "sse_parse_error" {
                    self.counters.invalid_frames += 1;
                }
                vec![self.emit_signal(RuntimeSignal::Error {
                    code: error.error_type,
                    message: error.message,
                    recoverable: true,
                })]
            }
        }
    }

    pub(crate) fn normalize_chat_compat_payload(
        &mut self,
        payload: ChatCompatPayload,
    ) -> Vec<RuntimeEnvelope> {
        match payload {
            ChatCompatPayload::Done => {
                tracing::trace!(
                    target: "vex::protocol",
                    "chat-compatible stream terminated with [DONE]"
                );
                let envelopes = self.close_chat_compat_tool_blocks(None);
                self.protocol_ingress.chat_compat_message_started = false;
                self.protocol_ingress.chat_compat_stream_terminated = true;
                self.protocol_ingress.answer_ended = true;
                self.protocol_ingress.chat_compat_tool_lifecycles.clear();
                envelopes
            }
            ChatCompatPayload::Chunk(chunk) => self.normalize_chat_compat_chunk(*chunk),
        }
    }

    /// An error said already that the answer is not whole, so its end needs no second one.
    pub(crate) fn early_end_is_reported(&mut self) {
        self.protocol_ingress.answer_ended = true;
    }

    pub(crate) fn emit_protocol_ingress_error(
        &mut self,
        code: String,
        message: String,
    ) -> RuntimeEnvelope {
        let _ = self.ensure_protocol_ingress_turn_started();
        self.emit_signal(RuntimeSignal::Error {
            code,
            message,
            recoverable: true,
        })
    }

    pub(crate) fn protocol_stream_terminated(&self) -> bool {
        self.protocol_ingress.chat_compat_stream_terminated
    }

    fn ensure_protocol_ingress_turn_started(&mut self) -> Vec<RuntimeEnvelope> {
        if self.protocol_ingress.turn_started {
            return Vec::new();
        }

        tracing::trace!(target: "vex::protocol", "protocol ingress pulse started");
        let envelope = self.start_pulse(1, None);
        self.protocol_ingress.turn_started = true;
        vec![envelope]
    }

    fn open_provider_stream_block(
        &mut self,
        index: usize,
        content_block: ProviderContentBlock,
    ) -> Vec<RuntimeEnvelope> {
        let mut envelopes = self.ensure_protocol_ingress_turn_started();
        if let ProviderContentBlock::ToolUse { id, input, .. } = &content_block
            && self.pending_tool_calls.contains_key(id.as_str())
        {
            self.protocol_ingress
                .repeated_calls
                .insert(index, (id.clone(), ArgumentText::from_start(input)));
            return envelopes;
        }
        match &content_block {
            ProviderContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => {
                envelopes.push(self.provider_result(
                    tool_use_id,
                    content.clone(),
                    *is_error,
                    false,
                ));
                return envelopes;
            }
            ProviderContentBlock::WebSearchToolResult {
                tool_use_id,
                content,
            } => {
                envelopes.push(self.provider_result(tool_use_id, content.clone(), false, true));
                return envelopes;
            }
            ProviderContentBlock::ServerToolUse { id, name, .. } => {
                self.protocol_ingress.server_indices.insert(index);
                self.protocol_ingress
                    .server_names
                    .insert(id.clone(), name.clone());
                return envelopes;
            }
            ProviderContentBlock::Thinking {
                signature: Some(_), ..
            } => envelopes.push(self.provider_annotation("signature", None)),
            ProviderContentBlock::Text { citations, .. } if !citations.is_empty() => envelopes
                .push(self.provider_annotation("citations", Some(serde_json::json!(citations)))),
            ProviderContentBlock::ToolUse {
                metadata: Some(value),
                id,
                ..
            } => envelopes.push(self.provider_annotation(
                "tool_metadata",
                Some(serde_json::json!({"id":id,"metadata":value})),
            )),
            _ => {}
        }
        let needs_text_normaliser = matches!(
            content_block,
            ProviderContentBlock::Text { .. }
                | ProviderContentBlock::Thinking { .. }
                | ProviderContentBlock::ThinkingData { .. }
        );
        if let ProviderContentBlock::ToolUse { id, name, .. }
        | ProviderContentBlock::ServerToolUse { id, name, .. } = &content_block
        {
            annotate_current_tool_span(name, id);
        }
        tracing::trace!(
            target: "vex::protocol",
            index,
            block_kind = provider_block_kind(&content_block),
            "opening provider stream block"
        );
        let Some((block, initial_delta)) = provider_stream_block(&content_block) else {
            return Vec::new();
        };

        self.protocol_ingress.open_blocks.insert(index);
        if needs_text_normaliser {
            self.protocol_ingress
                .tagged_text_normalisers
                .entry(index)
                .or_default();
        }
        envelopes.extend(self.open_block(index, block));
        if let Some(delta) = initial_delta.filter(|delta| !delta.is_empty()) {
            if needs_text_normaliser {
                envelopes.extend(self.apply_normalised_provider_text(index, &delta));
            } else {
                envelopes.extend(self.add_to_block(index, delta));
            }
        }
        envelopes
    }

    fn apply_provider_stream_delta(
        &mut self,
        index: usize,
        block_delta: ProviderBlockDelta,
    ) -> Vec<RuntimeEnvelope> {
        let is_text_delta = !matches!(&block_delta, ProviderBlockDelta::ToolArguments(_));
        let may_hold_calls = matches!(&block_delta, ProviderBlockDelta::Text(_));
        let delta_kind = provider_delta_kind(&block_delta);
        let delta = match block_delta {
            ProviderBlockDelta::Text(delta)
            | ProviderBlockDelta::Reasoning(delta)
            | ProviderBlockDelta::ToolArguments(delta) => delta,
        };
        if delta.is_empty() {
            tracing::trace!(
                target: "vex::protocol",
                index,
                delta_kind,
                "ignoring empty provider stream delta"
            );
            return Vec::new();
        }

        if let Some((_, sent)) = self.protocol_ingress.repeated_calls.get_mut(&index) {
            return match sent.push(&delta) {
                Added::PassedLimit => vec![self.arguments_too_large()],
                Added::Kept | Added::Ignored => Vec::new(),
            };
        }

        let mut envelopes = self.ensure_protocol_ingress_turn_started();
        if is_text_delta && !self.protocol_ingress.open_blocks.contains(&index) {
            self.protocol_ingress.open_blocks.insert(index);
            envelopes.extend(self.open_block(
                index,
                StreamBlock::Thinking {
                    content: String::new(),
                    collapsed: false,
                },
            ));
        }
        tracing::trace!(
            target: "vex::protocol",
            index,
            delta_kind,
            delta_bytes = delta.len(),
            "applying provider stream delta"
        );
        if may_hold_calls {
            envelopes.extend(self.apply_normalised_provider_text(index, &delta));
        } else {
            envelopes.extend(self.add_to_block(index, delta));
        }
        envelopes
    }

    fn close_provider_stream_block(&mut self, index: usize) -> Vec<RuntimeEnvelope> {
        if !self.protocol_ingress.open_blocks.remove(&index) {
            return Vec::new();
        }

        let mut envelopes = Vec::new();
        if let Some(mut normaliser) = self.protocol_ingress.tagged_text_normalisers.remove(&index) {
            envelopes.extend(self.emit_normalised_provider_chunks(index, normaliser.finish()));
        }

        tracing::trace!(
            target: "vex::protocol",
            index,
            "closing provider stream block"
        );
        envelopes.extend(self.close_block(index));
        envelopes
    }

    fn apply_normalised_provider_text(
        &mut self,
        index: usize,
        delta: &str,
    ) -> Vec<RuntimeEnvelope> {
        let chunks = self
            .protocol_ingress
            .tagged_text_normalisers
            .entry(index)
            .or_default()
            .normalise(delta);
        self.emit_normalised_provider_chunks(index, chunks)
    }

    fn emit_normalised_provider_chunks(
        &mut self,
        index: usize,
        chunks: Vec<NormalisedChunk>,
    ) -> Vec<RuntimeEnvelope> {
        let mut envelopes = Vec::new();
        for chunk in chunks {
            match chunk {
                NormalisedChunk::Text(text) => {
                    envelopes.extend(self.add_to_block(index, text));
                }
                NormalisedChunk::TaggedToolCall { name, input, typed } => {
                    self.protocol_ingress
                        .held_tagged_calls
                        .push((name, input, typed));
                }
            }
        }
        envelopes
    }

    fn emit_tagged_tool_call_from_text(
        &mut self,
        name: String,
        input: serde_json::Value,
        typed: bool,
    ) -> Vec<RuntimeEnvelope> {
        if self.protocol_ingress.has_native_tool_calls {
            tracing::debug!(
                target: "vex::protocol",
                %name,
                "suppressing tagged XML tool call — native tool_calls already received this turn"
            );
            return Vec::new();
        }
        if input.to_string().len() > MAX_ARGUMENT_BYTES {
            return vec![self.arguments_too_large()];
        }

        let index = self.protocol_ingress.next_tagged_tool_block_index;
        self.protocol_ingress.next_tagged_tool_block_index = self
            .protocol_ingress
            .next_tagged_tool_block_index
            .saturating_add(1);

        let mut envelopes = self.open_provider_stream_block(
            index,
            ProviderContentBlock::ToolUse {
                metadata: None,
                id: match typed {
                    true => format!("{WRITTEN_CALL_ID}{index}"),
                    false => format!("{UNTYPED_CALL_ID}{index}"),
                },
                name,
                input,
            },
        );
        envelopes.extend(self.close_provider_stream_block(index));
        envelopes
    }

    fn emit_provider_metadata(&mut self, metadata: StreamChunkMetadata) -> Vec<RuntimeEnvelope> {
        let mut envelopes = self.ensure_protocol_ingress_turn_started();
        envelopes.push(self.emit_signal(RuntimeSignal::ServerMetadata {
            metadata: Box::new(metadata),
        }));
        envelopes
    }

    fn emit_provider_usage(&mut self, usage: ApiUsage) -> Vec<RuntimeEnvelope> {
        self.emit_usage(Route::Messages, usage, PromptCount::WithoutCache)
    }

    fn emit_usage(
        &mut self,
        route: Route,
        usage: ApiUsage,
        count: impl Fn(u64) -> PromptCount,
    ) -> Vec<RuntimeEnvelope> {
        let mut envelopes = self.ensure_protocol_ingress_turn_started();
        self.counters.usage(route, &usage);
        let ingress = &mut self.protocol_ingress;
        if let Some(prompt) = usage.input_tokens {
            ingress.prompt_count = Some(count(prompt));
        }
        let Some(snapshot) = update_usage(&mut ingress.usage, usage, ingress.prompt_count) else {
            return envelopes;
        };
        envelopes.push(self.emit_signal(RuntimeSignal::UsageUpdated { usage: snapshot }));
        envelopes
    }

    fn normalize_chat_compat_chunk(&mut self, mut chunk: ChatCompatChunk) -> Vec<RuntimeEnvelope> {
        let mut envelopes = self.emit_chat_compat_message_start(&chunk);
        if let Some(timings) = &chunk.timings {
            self.counters.timings(timings);
        }
        if let Some(progress) = &chunk.prompt_progress {
            self.counters.progress(progress);
        }

        if let Some(mut usage) = chunk.usage.take() {
            if usage.service_tier.is_none() {
                usage.service_tier = chunk.service_tier.clone();
            }
            if let Some(metadata) = chat_compat_metadata(&chunk, None, None) {
                envelopes.extend(self.emit_provider_metadata(metadata));
            }
            envelopes.extend(self.emit_usage(Route::Chat, usage, PromptCount::Whole));
        }

        if chunk.choices.is_empty() {
            return envelopes;
        }

        for choice in std::mem::take(&mut chunk.choices) {
            let ChatCompatChoice {
                index: choice_index,
                delta,
                finish_reason,
                logprobs,
            } = choice;
            let ChatCompatDelta {
                role: _,
                content,
                reasoning_content,
                refusal,
                tool_calls,
            } = delta;

            tracing::trace!(
                target: "vex::protocol",
                choice_index = choice_index.unwrap_or_default(),
                content_state = text_field_state(content.as_deref()),
                content_bytes = content.as_ref().map(|text| text.len()).unwrap_or_default(),
                reasoning_state = text_field_state(reasoning_content.as_deref()),
                reasoning_bytes = reasoning_content
                    .as_ref()
                    .map(|text| text.len())
                    .unwrap_or_default(),
                refusal_state = text_field_state(refusal.as_deref()),
                tool_call_count = tool_calls.as_ref().map(|items| items.len()).unwrap_or_default(),
                finish_reason = finish_reason.as_deref().unwrap_or("none"),
                has_logprobs = logprobs.is_some(),
                "normalizing chat-compatible choice"
            );

            if let Some(text) = refusal.as_ref().filter(|text| !text.is_empty()) {
                envelopes.extend(self.ensure_protocol_ingress_turn_started());
                // Refusal text must bypass tagged tool parsing.
                envelopes
                    .push(self.emit_signal(RuntimeSignal::TranscriptLine { line: text.clone() }));
            }
            if let Some(content) = content {
                envelopes
                    .extend(self.apply_provider_stream_delta(0, ProviderBlockDelta::Text(content)));
            }

            if let Some(reasoning) = reasoning_content {
                envelopes.extend(
                    self.apply_provider_stream_delta(0, ProviderBlockDelta::Reasoning(reasoning)),
                );
            }

            if let Some(tool_calls) = tool_calls {
                for tool_call in tool_calls {
                    envelopes.extend(self.apply_chat_compat_tool_delta(choice_index, tool_call));
                }
            }

            let has_logprobs = logprobs.is_some();
            let mut metadata = chat_compat_metadata(&chunk, choice_index, logprobs);
            if refusal.is_some() || finish_reason.is_some() {
                let md = metadata.get_or_insert_with(Default::default);
                md.refusal = refusal.clone();
                md.finish_reason = finish_reason.clone();
            }
            let has_server_progress = metadata
                .as_ref()
                .is_some_and(|md| md.prompt_progress.is_some() || md.timings.is_some());

            if (refusal.is_some() || finish_reason.is_some() || has_logprobs || has_server_progress)
                && let Some(metadata) = metadata
            {
                envelopes.extend(self.emit_provider_metadata(metadata));
            }

            if let Some(finish_reason) = finish_reason.as_deref() {
                crate::observability::set_span_attributes(
                    &tracing::Span::current(),
                    [KeyValue::new(
                        semconv::GEN_AI_RESPONSE_FINISH_REASONS,
                        finish_reason.to_string(),
                    )],
                );
            }
            if finish_reason.is_some() {
                self.protocol_ingress.answer_ended = true;
                envelopes.extend(
                    self.close_chat_compat_tool_blocks(Some(choice_index.unwrap_or_default())),
                );
            }
        }

        envelopes
    }

    fn emit_chat_compat_message_start(&mut self, chunk: &ChatCompatChunk) -> Vec<RuntimeEnvelope> {
        if self.protocol_ingress.chat_compat_message_started {
            return Vec::new();
        }

        let role = chunk
            .choices
            .iter()
            .find_map(|choice| choice.delta.role.clone());
        let metadata = chat_compat_metadata(chunk, None, None);
        let has_message_fields =
            chunk.id.is_some() || chunk.model.is_some() || role.is_some() || metadata.is_some();
        if !has_message_fields {
            return Vec::new();
        }

        tracing::trace!(
            target: "vex::protocol",
            role = role.as_deref().unwrap_or("unknown"),
            "observed chat-compatible message start"
        );
        let mut envelopes = self.ensure_protocol_ingress_turn_started();
        self.protocol_ingress.chat_compat_message_started = true;

        if role.is_some() {
            self.protocol_ingress.chat_compat_stream_terminated = false;
        }
        if let Some(metadata) = message_start_metadata(metadata) {
            envelopes.extend(self.emit_provider_metadata(metadata));
        }
        envelopes
    }

    fn apply_chat_compat_tool_delta(
        &mut self,
        choice_index: Option<usize>,
        tool_call: ChatCompatToolCallDelta,
    ) -> Vec<RuntimeEnvelope> {
        if self.protocol_ingress.chat_compat_stream_terminated {
            tracing::debug!(
                target: "vex::protocol",
                choice_index = choice_index.unwrap_or_default(),
                "ignoring late chat-compatible tool delta after stream termination"
            );

            return Vec::new();
        }

        let mut envelopes = self.ensure_protocol_ingress_turn_started();
        let raw_index = tool_call.index.unwrap_or(0);
        let choice = choice_index.unwrap_or_default();
        if choice > MAX_TOOL_CALL_INDEX
            || tool_call
                .index
                .is_some_and(|index| index > MAX_TOOL_CALL_INDEX)
        {
            return vec![self.emit_protocol_ingress_error(
                "invalid_tool_index".into(),
                "Tool or choice index exceeds stream bounds".into(),
            )];
        }
        let block_index = choice * (MAX_TOOL_CALL_INDEX + 1) + raw_index + 1;
        let has_id = tool_call.id.as_ref().is_some_and(|id| !id.is_empty());
        let has_function = tool_call.function.is_some();
        let has_name = tool_call
            .function
            .as_ref()
            .and_then(|function| function.name.as_ref())
            .is_some_and(|name| !name.is_empty());
        let arguments_shape = tool_call
            .function
            .as_ref()
            .and_then(|function| function.arguments.as_ref())
            .map(chat_compat_arguments_shape)
            .unwrap_or("none");
        let arguments_bytes = tool_call
            .function
            .as_ref()
            .and_then(|function| function.arguments.as_ref())
            .map(chat_compat_arguments_bytes)
            .unwrap_or_default();
        let _ = (choice_index, tool_call.call_type);

        tracing::debug!(
            target: "vex::protocol",
            choice_index = choice_index.unwrap_or_default(),
            raw_index,
            block_index,
            has_id,
            has_function,
            has_name,
            arguments_shape,
            arguments_bytes,
            "processing chat-compatible tool delta"
        );

        let (
            start_block,
            partial_json,
            lifecycle_after,
            pending_argument_bytes,
            has_materialized_arguments,
        ) = {
            let state = self
                .protocol_ingress
                .chat_compat_tool_lifecycles
                .entry(block_index)
                .or_default();

            if state.lifecycle == ToolCallLifecycle::Closed {
                return Vec::new();
            }

            if let Some(id) = tool_call.id
                && !id.is_empty()
            {
                state.id = id;
            }
            if let Some(function) = tool_call.function {
                if let Some(name) = function.name
                    && !name.is_empty()
                {
                    state.name = name;
                }
                if let Some(arguments) = function.arguments {
                    match arguments {
                        ChatCompatFunctionArguments::String(arguments) => {
                            if let Some(value) = state.materialized_arguments.take()
                                && let Ok(serialized) = serde_json::to_string(&value)
                            {
                                state.pending_arguments.push_str(&serialized);
                            }
                            state.pending_arguments.push_str(&arguments);
                        }
                        ChatCompatFunctionArguments::Json(arguments) => {
                            if state.lifecycle == ToolCallLifecycle::Discovered
                                && state.pending_arguments.is_empty()
                            {
                                state.materialized_arguments = Some(arguments);
                            } else if let Ok(serialized) = serde_json::to_string(&arguments) {
                                if let Some(value) = state.materialized_arguments.take()
                                    && let Ok(materialized) = serde_json::to_string(&value)
                                {
                                    state.pending_arguments.push_str(&materialized);
                                }
                                state.pending_arguments.push_str(&serialized);
                            }
                        }
                    }
                }
            }

            if state.name.is_empty() && state.pending_arguments.len() > MAX_ARGUMENT_BYTES {
                state.pending_arguments = String::new();
                state.lifecycle = ToolCallLifecycle::Closed;
                envelopes.push(self.arguments_too_large());
                return envelopes;
            }

            let start_block = (state.lifecycle == ToolCallLifecycle::Discovered
                && !state.name.is_empty())
            .then(|| {
                let id = if state.id.is_empty() {
                    format!("toolu_chat_compat_{block_index}")
                } else {
                    state.id.clone()
                };
                state.lifecycle = ToolCallLifecycle::Opened;
                ProviderContentBlock::ToolUse {
                    metadata: None,
                    id,
                    name: state.name.clone(),
                    input: state
                        .materialized_arguments
                        .take()
                        .unwrap_or_else(empty_json_object),
                }
            });

            let partial_json = (state.lifecycle == ToolCallLifecycle::Opened
                && !state.pending_arguments.is_empty())
            .then(|| std::mem::take(&mut state.pending_arguments));

            (
                start_block,
                partial_json,
                state.lifecycle,
                state.pending_arguments.len(),
                state.materialized_arguments.is_some(),
            )
        };

        tracing::debug!(
            target: "vex::protocol",
            choice_index = choice_index.unwrap_or_default(),
            block_index,
            lifecycle = tool_call_lifecycle_name(lifecycle_after),
            pending_argument_bytes,
            has_materialized_arguments,
            emitted_start_block = start_block.is_some(),
            emitted_partial_argument_bytes = partial_json.as_ref().map(|json| json.len()).unwrap_or_default(),
            "normalized chat-compatible tool delta"
        );

        if let Some(content_block) = start_block {
            tracing::debug!(
                target: "vex::protocol",
                block_index,
                "opening chat-compatible tool block"
            );
            self.protocol_ingress.has_native_tool_calls = true;
            envelopes.extend(self.open_provider_stream_block(block_index, content_block));
        }
        if let Some(partial_json) = partial_json {
            tracing::debug!(
                target: "vex::protocol",
                block_index,
                partial_bytes = partial_json.len(),
                "applying chat-compatible tool arguments delta"
            );
            envelopes.extend(self.apply_provider_stream_delta(
                block_index,
                ProviderBlockDelta::ToolArguments(partial_json),
            ));
        }
        envelopes
    }

    fn close_chat_compat_tool_blocks(&mut self, choice: Option<usize>) -> Vec<RuntimeEnvelope> {
        let to_close: Vec<usize> = self
            .protocol_ingress
            .chat_compat_tool_lifecycles
            .iter_mut()
            .filter(|(index, _)| {
                choice.is_none_or(|c| (**index - 1) / (MAX_TOOL_CALL_INDEX + 1) == c)
            })
            .filter_map(|(index, state)| match state.lifecycle {
                ToolCallLifecycle::Opened => {
                    state.lifecycle = ToolCallLifecycle::Closed;
                    Some(*index)
                }
                ToolCallLifecycle::Discovered => {
                    state.lifecycle = ToolCallLifecycle::Closed;
                    None
                }
                ToolCallLifecycle::Closed => None,
            })
            .collect();

        let mut envelopes = Vec::new();
        for index in to_close {
            tracing::debug!(
                target: "vex::protocol",
                index,
                "closing chat-compatible tool block"
            );
            envelopes.extend(self.close_provider_stream_block(index));
        }
        envelopes
    }
}

fn text_field_state(value: Option<&str>) -> &'static str {
    match value {
        Some("") => "empty",
        Some(_) => "text",
        None => "missing_or_null",
    }
}

fn chat_compat_arguments_shape(arguments: &ChatCompatFunctionArguments) -> &'static str {
    match arguments {
        ChatCompatFunctionArguments::String(_) => "string",
        ChatCompatFunctionArguments::Json(_) => "json",
    }
}

fn chat_compat_arguments_bytes(arguments: &ChatCompatFunctionArguments) -> usize {
    match arguments {
        ChatCompatFunctionArguments::String(arguments) => arguments.len(),
        ChatCompatFunctionArguments::Json(arguments) => arguments.to_string().len(),
    }
}

fn tool_call_lifecycle_name(lifecycle: ToolCallLifecycle) -> &'static str {
    match lifecycle {
        ToolCallLifecycle::Discovered => "discovered",
        ToolCallLifecycle::Opened => "opened",
        ToolCallLifecycle::Closed => "closed",
    }
}

fn decode_provider_content_block(value: serde_json::Value) -> Result<ProviderContentBlock, String> {
    let block_type = value
        .get("type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("<missing>")
        .to_string();

    serde_json::from_value::<ProviderContentBlock>(value)
        .map_err(|err| format!("type={block_type}: {err}"))
}

fn provider_stream_block(
    content_block: &ProviderContentBlock,
) -> Option<(StreamBlock, Option<String>)> {
    match content_block {
        ProviderContentBlock::Text { text, .. } => Some((
            StreamBlock::Thinking {
                content: String::new(),
                collapsed: false,
            },
            Some(text.clone()),
        )),
        ProviderContentBlock::Thinking { thinking, .. } => Some((
            StreamBlock::Thinking {
                content: String::new(),
                collapsed: false,
            },
            Some(thinking.clone()),
        )),
        ProviderContentBlock::ThinkingData { data } => Some((
            StreamBlock::Thinking {
                content: String::new(),
                collapsed: false,
            },
            Some(data.clone()),
        )),
        ProviderContentBlock::ToolUse {
            id, name, input, ..
        }
        | ProviderContentBlock::ServerToolUse { id, name, input } => Some((
            StreamBlock::ToolCall {
                id: id.clone(),
                name: name.clone(),
                input: input.clone(),
                status: ToolStatus::Pending,
            },
            None,
        )),
        ProviderContentBlock::ToolResult { .. }
        | ProviderContentBlock::WebSearchToolResult { .. } => None,
    }
}

/// `null` says that a call has no arguments, as in chat-compat.
fn null_is_empty<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<serde_json::Value, D::Error> {
    Ok(Option::deserialize(input)?.unwrap_or_else(empty_json_object))
}

fn provider_block_delta(delta: &ProviderDelta) -> Option<ProviderBlockDelta> {
    if let Some(text) = delta.text.as_deref()
        && !text.is_empty()
    {
        return Some(ProviderBlockDelta::Text(text.to_string()));
    }
    if let Some(thinking) = delta.thinking.as_deref()
        && !thinking.is_empty()
    {
        return Some(ProviderBlockDelta::Reasoning(thinking.to_string()));
    }
    if let Some(partial_json) = delta.partial_json.as_deref()
        && !partial_json.is_empty()
    {
        return Some(ProviderBlockDelta::ToolArguments(partial_json.to_string()));
    }

    None
}

fn message_start_metadata(metadata: Option<StreamChunkMetadata>) -> Option<StreamChunkMetadata> {
    let mut metadata = metadata?;
    metadata.prompt_progress = None;
    metadata.timings = None;

    (metadata.response_id.is_some()
        || metadata.model.is_some()
        || metadata.object.is_some()
        || metadata.created.is_some()
        || metadata.system_fingerprint.is_some()
        || metadata.service_tier.is_some()
        || metadata.choice_index.is_some()
        || metadata.logprobs.is_some())
    .then_some(metadata)
}

fn chat_compat_metadata(
    chunk: &ChatCompatChunk,
    choice_index: Option<usize>,
    logprobs: Option<serde_json::Value>,
) -> Option<StreamChunkMetadata> {
    let metadata = StreamChunkMetadata {
        response_id: chunk.id.clone(),
        model: chunk.model.clone(),
        object: chunk.object.clone(),
        created: chunk.created,
        system_fingerprint: chunk.system_fingerprint.clone(),
        service_tier: chunk.service_tier.clone(),
        choice_index,
        logprobs,
        prompt_progress: chunk.prompt_progress.clone(),
        timings: chunk.timings.clone(),
        ..Default::default()
    };
    (metadata.response_id.is_some()
        || metadata.model.is_some()
        || metadata.object.is_some()
        || metadata.created.is_some()
        || metadata.system_fingerprint.is_some()
        || metadata.service_tier.is_some()
        || metadata.choice_index.is_some()
        || metadata.logprobs.is_some()
        || metadata.prompt_progress.is_some()
        || metadata.timings.is_some())
    .then_some(metadata)
}

/// Streaming counters are cumulative snapshots. Missing fields retain the last observed value.
/// `input` is the whole prompt on both protocols, and the two cache counters are parts of it.
fn update_usage(
    previous: &mut Option<TokenUsageEnvelope>,
    usage: ApiUsage,
    prompt: Option<PromptCount>,
) -> Option<TokenUsageEnvelope> {
    let searches = usage
        .server_tool_use
        .and_then(|value| value.web_search_requests)
        .or(usage.web_search_requests);
    if usage.input_tokens.is_none()
        && usage.output_tokens.is_none()
        && usage.cache_creation_input_tokens.is_none()
        && usage.cache_read_input_tokens.is_none()
        && usage.prompt_tokens_details.is_none()
        && usage.completion_tokens_details.is_none()
        && usage.prefix_cache.is_none()
        && searches.is_none()
    {
        return None;
    }
    let current = previous.get_or_insert_with(Default::default);
    if let Some(n) = usage.output_tokens {
        current.output = n;
    }
    if let Some(n) = usage.cache_creation_input_tokens {
        current.cache_creation_input = n;
    }
    if let Some(n) = usage.cache_read_input_tokens {
        current.cache_read_input = n;
    }
    if let Some(details) = usage.prompt_tokens_details {
        if let (None, Some(n)) = (usage.cache_read_input_tokens, details.cached_tokens) {
            current.cache_read_input = n;
        }
        current.prompt_tokens_details = Some(details);
    }
    current.input = match prompt {
        Some(PromptCount::Whole(n)) => n,
        Some(PromptCount::WithoutCache(n)) => n
            .saturating_add(current.cache_creation_input)
            .saturating_add(current.cache_read_input),
        None => current.input,
    };
    if let Some(details) = usage.completion_tokens_details {
        current.completion_tokens_details = Some(details);
    }
    if let Some(cache) = usage.prefix_cache {
        current.prefix_cache = Some(cache);
    }
    if searches.is_some() {
        current.web_search_requests = searches;
    }
    Some(current.clone())
}
