use super::{IngressPayload, StreamOutputMode, StreamParser};
use crate::runtime::json_handoff::RuntimeEnvelopeNormalizer;
use crate::runtime::{RuntimeEnvelope, RuntimeSignal};
use std::sync::atomic::{AtomicU64, Ordering};

const INCOMPLETE_FRAME: (&str, &str) = ("incomplete_sse_frame", "Stream ended inside an SSE frame");

static NEXT_STREAM_TASK_ID: AtomicU64 = AtomicU64::new(1);

pub(super) struct IngressProtocolAdapter {
    normalizer: RuntimeEnvelopeNormalizer,
}

impl IngressProtocolAdapter {
    fn new() -> Self {
        Self {
            normalizer: RuntimeEnvelopeNormalizer::new(next_stream_task_id()),
        }
    }

    fn finish_stream_turn(&mut self) -> Vec<RuntimeEnvelope> {
        self.normalizer.finish_protocol_ingress_turn()
    }

    /// The bytes stopped inside a frame. The answer still ends like any other: its blocks close,
    /// its counts stay, and its events keep one name and one order.
    fn finish_inside_frame(&mut self) -> Vec<RuntimeEnvelope> {
        let mut envelopes = vec![self.emit_protocol_error(
            INCOMPLETE_FRAME.0.to_string(),
            INCOMPLETE_FRAME.1.to_string(),
        )];
        self.normalizer.early_end_is_reported();
        self.normalizer.counters.invalid_frames += 1;
        envelopes.extend(self.finish_stream_turn());
        envelopes
    }

    fn adapt_payload(&mut self, payload: IngressPayload) -> Vec<RuntimeEnvelope> {
        match payload {
            IngressPayload::Provider(item) => self.normalizer.normalize_provider_stream_item(*item),
            IngressPayload::ChatCompat(payload) => {
                self.normalizer.normalize_chat_compat_payload(payload)
            }
        }
    }

    fn emit_protocol_error(&mut self, code: String, message: String) -> RuntimeEnvelope {
        self.normalizer.emit_protocol_ingress_error(code, message)
    }

    fn protocol_stream_terminated(&self) -> bool {
        self.normalizer.protocol_stream_terminated()
    }
}

impl StreamParser {
    pub fn finish(&mut self) -> Vec<RuntimeEnvelope> {
        if self.buffer.iter().any(|b| !b.is_ascii_whitespace()) {
            self.buffer.clear();
            if self.output_mode == StreamOutputMode::ProtocolAdapter {
                return self.protocol_adapter_mut().finish_inside_frame();
            }
            return vec![
                self.protocol_stream_error_envelope(INCOMPLETE_FRAME.0, INCOMPLETE_FRAME.1.into()),
            ];
        }
        if self.output_mode != StreamOutputMode::ProtocolAdapter {
            return Vec::new();
        }

        self.protocol_adapter_mut().finish_stream_turn()
    }

    pub(super) fn adapt_protocol_payload(
        &mut self,
        payload: IngressPayload,
    ) -> Vec<RuntimeEnvelope> {
        if self.output_mode == StreamOutputMode::RuntimeEnvelope {
            return vec![self.protocol_stream_error_envelope(
                "mixed_sse_protocol",
                "received provider or chat-compatible stream data after RuntimeEnvelope passthrough began"
                    .to_string(),
            )];
        }

        self.output_mode = StreamOutputMode::ProtocolAdapter;
        self.protocol_adapter_mut().adapt_payload(payload)
    }

    pub(super) fn protocol_stream_error_envelope(
        &mut self,
        code: &str,
        message: String,
    ) -> RuntimeEnvelope {
        if self.output_mode != StreamOutputMode::ProtocolAdapter {
            let mut normalizer = RuntimeEnvelopeNormalizer::new(next_stream_task_id());
            let _ = normalizer.start_pulse(1, None);
            return normalizer.emit_signal(RuntimeSignal::Error {
                code: code.to_string(),
                message,
                recoverable: true,
            });
        }

        self.output_mode = StreamOutputMode::ProtocolAdapter;
        self.protocol_adapter_mut()
            .emit_protocol_error(code.to_string(), message)
    }

    /// What this answer has said about its prompt so far.
    pub(crate) fn counters(&self) -> crate::runtime::json_handoff::counters::Counters {
        let adapter = self.protocol_adapter.as_ref();
        adapter.map_or_else(Default::default, |adapter| adapter.normalizer.counters)
    }

    pub(crate) fn protocol_stream_terminated(&self) -> bool {
        self.protocol_adapter
            .as_ref()
            .is_some_and(IngressProtocolAdapter::protocol_stream_terminated)
    }

    pub(super) fn enter_runtime_envelope_mode(
        &mut self,
        envelope: RuntimeEnvelope,
    ) -> Vec<RuntimeEnvelope> {
        if self.output_mode == StreamOutputMode::ProtocolAdapter {
            return vec![self.protocol_stream_error_envelope(
                "mixed_sse_protocol",
                "received RuntimeEnvelope passthrough after provider or chat-compatible adaptation began"
                    .to_string(),
            )];
        }

        self.output_mode = StreamOutputMode::RuntimeEnvelope;
        vec![envelope]
    }

    fn protocol_adapter_mut(&mut self) -> &mut IngressProtocolAdapter {
        self.protocol_adapter
            .get_or_insert_with(IngressProtocolAdapter::new)
    }
}

fn next_stream_task_id() -> String {
    let id = NEXT_STREAM_TASK_ID.fetch_add(1, Ordering::Relaxed);
    format!("api_stream_{id}")
}
