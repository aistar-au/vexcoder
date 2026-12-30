use super::{IngressPayload, StreamError, StreamOutputMode, StreamParser};
use crate::runtime::json_handoff::RuntimeEnvelopeNormalizer;
use crate::runtime::{RuntimeEnvelope, RuntimeSignal};
use anyhow::Result;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_STREAM_TASK_ID: AtomicU64 = AtomicU64::new(1);

pub(super) struct IngressProtocolAdapter {
    normalizer: RuntimeEnvelopeNormalizer,
}

impl IngressProtocolAdapter {
    fn new() -> Self {
        let id = NEXT_STREAM_TASK_ID.fetch_add(1, Ordering::Relaxed);
        #[cfg(test)]
        let id = crate::test_support::PARITY_INPUT
            .try_with(|input| input.0)
            .unwrap_or(id);
        Self {
            normalizer: RuntimeEnvelopeNormalizer::new(format!("api_stream_{id}")),
        }
    }

    fn adapt_payload(&mut self, payload: IngressPayload) -> Result<Vec<RuntimeEnvelope>> {
        Ok(match payload {
            IngressPayload::Provider(item) => {
                self.normalizer.normalize_provider_stream_item(*item)?
            }
            IngressPayload::ChatCompat(payload) => {
                self.normalizer.normalize_chat_compat_payload(payload)?
            }
        })
    }
}

impl StreamParser {
    /// The connection selects provider input before the first record arrives.
    pub(crate) fn for_provider() -> Self {
        Self {
            output_mode: StreamOutputMode::ProtocolAdapter,
            protocol_adapter: Some(IngressProtocolAdapter::new()),
            ..Self::new()
        }
    }

    pub fn finish(&mut self) -> Result<Vec<RuntimeEnvelope>> {
        if let Some(error) = self.take_error() {
            return Err(error);
        }
        if self.stopped {
            return Ok(Vec::new());
        }
        self.stopped = true;
        if self.records.incomplete() {
            return Err(StreamError::Incomplete.into());
        }
        match self.output_mode {
            StreamOutputMode::RuntimeEnvelope => {
                self.checkpoint
                    .cursor
                    .finish()
                    .map_err(StreamError::Order)?;
                Ok(Vec::new())
            }
            StreamOutputMode::ProtocolAdapter => {
                let adapter = self
                    .protocol_adapter
                    .as_mut()
                    .expect("active protocol adapter");
                Ok(adapter.normalizer.finish_protocol_ingress_turn()?)
            }
            StreamOutputMode::Undecided => Ok(Vec::new()),
        }
    }

    pub(crate) fn adapt_protocol_payload(
        &mut self,
        payload: IngressPayload,
    ) -> Result<Vec<RuntimeEnvelope>> {
        if self.stopped {
            return Ok(Vec::new());
        }
        if self.output_mode == StreamOutputMode::RuntimeEnvelope {
            return Err(StreamError::Mixed.into());
        }
        let adapter = self
            .protocol_adapter
            .get_or_insert_with(IngressProtocolAdapter::new);
        let mut frames = adapter
            .adapt_payload(payload)
            .inspect_err(|_| self.stopped = true)?;
        self.output_mode = StreamOutputMode::ProtocolAdapter;
        if let Some(index) = frames
            .iter()
            .position(|frame| matches!(frame.signal, RuntimeSignal::Error { .. }))
        {
            // A genuine provider error is part of the upstream response. Keep
            // it, but never finalize candidates from the unsuccessful round.
            frames.truncate(index + 1);
            self.stopped = true;
        }
        Ok(frames)
    }

    pub(crate) fn provider_mode(&self) -> bool {
        self.output_mode == StreamOutputMode::ProtocolAdapter
    }

    pub(crate) fn protocol_stream_terminated(&self) -> bool {
        self.stopped
            || self
                .protocol_adapter
                .as_ref()
                .is_some_and(|a| a.normalizer.protocol_stream_terminated())
    }
}
