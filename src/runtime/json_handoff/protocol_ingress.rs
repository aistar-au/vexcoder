use super::{
    CallOrigin, FrameBuilder, OrderError, PulseEndContext, RuntimeEnvelope, RuntimeSignal,
    TokenUsageEnvelope, UiUpdate,
};
use crate::api::stream::chat_compat::{ChatCompatChunk, ChatCompatPayload};
use crate::api::stream::{MAX_TOOL_CALL_INDEX, NormalisedChunk, StreamTextNormaliser};
use crate::runtime::ModelProtocol;
use crate::state::{StreamBlock, ToolStatus};
use crate::types::{ApiUsage, StreamChunkMetadata};
use calls::{Calls, Candidate, Fault};
use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute as semconv;
use std::collections::{BTreeMap, BTreeSet};

mod calls;
mod messages;
mod round;
#[cfg(test)]
mod tests;

type Frames = Result<Vec<RuntimeEnvelope>, OrderError>;

#[derive(Default)]
pub(super) struct RoundFacts {
    pub(super) server_names: BTreeMap<String, String>,
    protocol: Option<ModelProtocol>,
    blocks: BTreeMap<usize, Block>,
    seen: BTreeSet<usize>,
    calls: Calls,
    pending_written_text: String,
    usage: Option<TokenUsageEnvelope>,
    message_started: bool,
    answer_ended: bool,
    tool_stop: bool,
    unsupported_choice: bool,
    terminated: bool,
    failure: Option<Fault>,
    reasoning: bool,
    visible: bool,
}

enum Block {
    Text(StreamTextNormaliser),
    Thinking,
    Tool,
    Opaque,
}

impl TokenUsageEnvelope {
    // The published Messages counter excludes both cache fields. Chat
    // prompt_tokens already includes all cached prompt tokens.
    pub(crate) fn whole_input(&self, protocol: ModelProtocol) -> Option<u64> {
        match protocol {
            ModelProtocol::ChatCompat => Some(self.input),
            ModelProtocol::MessagesV1 => self
                .input
                .checked_add(self.cache_creation_input)?
                .checked_add(self.cache_read_input),
        }
    }
}

impl<Source> FrameBuilder<Source> {
    pub(crate) fn protocol_stream_terminated(&self) -> bool {
        self.protocol_ingress.terminated
    }

    fn provider_fault(&mut self, fault: Fault) -> Result<RuntimeEnvelope, OrderError> {
        let (code, message) = fault.diagnostic();
        use super::CallRecovery;
        let mut frame = self.emit_protocol_ingress_error(code.into(), message.into())?;
        frame.recovery = match fault {
            Fault::TextLimit
                if self.protocol_ingress.visible
                    && !self.protocol_ingress.calls.has_candidates() =>
            {
                Some(CallRecovery::TextLimit)
            }
            Fault::BrokenText => Some(CallRecovery::BrokenWritten),
            Fault::Cut => Some(CallRecovery::Cut {
                edit: self.protocol_ingress.calls.has_file_edit(),
                rename: self.protocol_ingress.calls.cut_rename(),
            }),
            _ => None,
        };
        Ok(frame)
    }

    pub(crate) fn emit_protocol_ingress_error(
        &mut self,
        code: String,
        message: String,
    ) -> Result<RuntimeEnvelope, OrderError> {
        self.emit_signal(RuntimeSignal::Error {
            code,
            message,
            recoverable: true,
        })
    }

    fn metadata(&mut self, metadata: StreamChunkMetadata) -> Result<RuntimeEnvelope, OrderError> {
        self.emit_signal(RuntimeSignal::ServerMetadata {
            metadata: Box::new(metadata),
        })
    }

    fn usage(&mut self, usage: ApiUsage) -> Frames {
        self.reserve(1)?;
        let Some(usage) = update_usage(&mut self.protocol_ingress.usage, usage) else {
            return Ok(Vec::new());
        };
        Ok(vec![
            self.emit_signal(RuntimeSignal::UsageUpdated { usage })?,
        ])
    }

    pub(crate) fn normalize_chat_compat_payload(&mut self, payload: ChatCompatPayload) -> Frames {
        match payload {
            ChatCompatPayload::Done => {
                self.protocol_ingress.terminated = true;
                Ok(Vec::new())
            }
            ChatCompatPayload::Chunk(chunk) => self.normalize_chat_compat_chunk(*chunk),
        }
    }

    fn normalize_chat_compat_chunk(&mut self, mut chunk: ChatCompatChunk) -> Frames {
        let mut frames = self.protocol_start(ModelProtocol::ChatCompat)?;
        if !self.protocol_ingress.message_started
            && (chunk.choices.iter().any(|c| c.delta.role.is_some())
                || chunk.id.is_some()
                || chunk.model.is_some())
        {
            self.protocol_ingress.message_started = true;
            if let Some(metadata) = message_start_metadata(chat_compat_metadata(&chunk, None, None))
            {
                frames.push(self.metadata(metadata)?);
            }
        }

        if let Some(mut usage) = chunk.usage.take() {
            if usage.service_tier.is_none() {
                usage.service_tier = chunk.service_tier.clone();
            }
            if let Some(metadata) = chat_compat_metadata(&chunk, None, None) {
                frames.push(self.metadata(metadata)?);
            }
            frames.extend(self.usage(usage)?);
        }

        let multi = chunk.choices.len() > 1;
        for choice in std::mem::take(&mut chunk.choices) {
            let delta = choice.delta;
            let active = delta.content.as_ref().is_some_and(|s| !s.is_empty())
                || delta
                    .tool_calls
                    .as_ref()
                    .is_some_and(|calls| !calls.is_empty());
            // Preserve metadata and refusal text. Only one choice may authorize a call.
            let supported = !multi && choice.index.unwrap_or_default() == 0;
            self.protocol_ingress.unsupported_choice |= !supported;
            if active && (!supported || self.protocol_ingress.answer_ended) {
                frames.push(self.provider_fault(Fault::Index)?);
                break;
            }
            self.protocol_ingress.reasoning |= delta.reasoning_content.is_some();
            if let Some(text) = &delta.refusal {
                self.protocol_ingress.failure = Some(Fault::Incomplete);
                if !text.is_empty() {
                    frames.push(
                        self.emit_signal(RuntimeSignal::TranscriptLine { line: text.clone() })?,
                    );
                }
            }
            if let Some(content) = delta.content.filter(|s| !s.is_empty()) {
                if let Some(Block::Text(normaliser)) = self.protocol_ingress.blocks.get_mut(&0) {
                    let chunks = normaliser.normalise(&content);
                    frames.extend(self.emit_chunks(0, chunks)?);
                } else {
                    frames.extend(self.text_start(0, &content)?);
                }
            }
            for call in delta.tool_calls.into_iter().flatten() {
                if let Err(fault) = self.protocol_ingress.calls.chat(call) {
                    frames.push(self.provider_fault(fault)?);
                    return Ok(frames);
                }
            }
            let mut metadata = chat_compat_metadata(&chunk, choice.index, choice.logprobs);
            if delta.refusal.is_some() || choice.finish_reason.is_some() {
                let md = metadata.get_or_insert_with(Default::default);
                md.refusal = delta.refusal;
                md.finish_reason = choice.finish_reason.clone();
            }
            if let Some(metadata) = metadata.filter(|m| {
                m.refusal.is_some()
                    || m.finish_reason.is_some()
                    || m.logprobs.is_some()
                    || m.prompt_progress.is_some()
                    || m.timings.is_some()
            }) {
                frames.push(self.metadata(metadata)?);
            }

            if let Some(reason) = choice.finish_reason.filter(|_| supported) {
                crate::observability::set_span_attributes(
                    &tracing::Span::current(),
                    [KeyValue::new(
                        semconv::GEN_AI_RESPONSE_FINISH_REASONS,
                        reason.clone(),
                    )],
                );
                if self.protocol_ingress.answer_ended {
                    frames.push(self.provider_fault(Fault::Incomplete)?);
                    break;
                }
                self.protocol_ingress
                    .stop(&reason, ModelProtocol::ChatCompat);
                if let Err(fault) = self.protocol_ingress.calls.close_chat() {
                    frames.push(self.provider_fault(fault)?);
                    break;
                }
            }
        }
        Ok(frames)
    }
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

// Streaming counters are cumulative snapshots. Missing fields retain the last observed value.
fn update_usage(
    previous: &mut Option<TokenUsageEnvelope>,
    usage: ApiUsage,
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
    if let Some(n) = usage.input_tokens {
        current.input = n;
    }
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
        current.prompt_tokens_details = Some(details);
    }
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
