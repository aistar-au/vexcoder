use self::ingress_adapter::IngressProtocolAdapter;
use self::provider::ProviderStreamItem;
use self::sse_framing::SseRecords;

pub(crate) mod chat_compat;
mod envelope_cursor;
mod ingress_adapter;
pub(crate) mod provider;
mod sse_framing;
pub(crate) mod strict_json;
pub(crate) mod text_normaliser;

pub(crate) use self::chat_compat::ChatCompatPayload;
pub(crate) use self::envelope_cursor::EnvelopeCursor;
pub use self::text_normaliser::{NormalisedChunk, StreamTextNormaliser};

const MAX_SSE_BUFFER_BYTES: usize = 1_048_576;

pub(crate) const MAX_TOOL_CALL_INDEX: usize = 1_024;

pub(crate) enum IngressPayload {
    Provider(Box<ProviderStreamItem>),
    ChatCompat(ChatCompatPayload),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum StreamOutputMode {
    #[default]
    Undecided,
    RuntimeEnvelope,
    ProtocolAdapter,
}

/// One terminal decoder failure. This error travels through SignalStream
/// without manufacturing a frame or advancing its sequence.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StreamError {
    #[error("{0}")]
    Schema(#[source] anyhow::Error),
    #[error("invalid_runtime_envelope: {0}")]
    Order(#[source] anyhow::Error),
    #[error("invalid_runtime_envelope: unsupported field value")]
    InvalidValue(#[source] serde_json::Error),
    #[error("invalid_runtime_envelope: frame too large")]
    EnvelopeTooLarge,
    #[error("invalid_runtime_envelope: duplicate key: {0}")]
    DuplicateKey(serde_json::Error),
    #[error("sse_parse_error: malformed JSON: {0}")]
    Json(serde_json::Error),
    #[error("sse_parse_error: {0}")]
    InvalidRecord(&'static str),
    #[error("mixed_sse_protocol")]
    Mixed,
    #[error("sse_buffer_overflow: SSE frame exceeds {MAX_SSE_BUFFER_BYTES} bytes")]
    Overflow,
    #[error("incomplete_sse_frame")]
    Incomplete,
    #[error("unknown_provider_event")]
    UnknownProviderEvent,
}

/// Resume only an accepted canonical stream. Partial records and provider state
/// are never checkpoints.
#[derive(Clone, Default)]
pub struct StreamCheckpoint {
    cursor: EnvelopeCursor,
    last_frame_id: Option<String>,
    reconnect_delay_ms: Option<u64>,
}

#[derive(Default)]
pub struct StreamParser {
    records: SseRecords,
    checkpoint: StreamCheckpoint,
    output_mode: StreamOutputMode,
    protocol_adapter: Option<IngressProtocolAdapter>,
    stopped: bool,
    pending_error: Option<anyhow::Error>,
}

impl StreamParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn checkpoint(&self) -> Option<StreamCheckpoint> {
        (self.output_mode == StreamOutputMode::RuntimeEnvelope).then(|| self.checkpoint.clone())
    }

    pub fn resume(checkpoint: StreamCheckpoint) -> Self {
        Self {
            checkpoint,
            output_mode: StreamOutputMode::RuntimeEnvelope,
            ..Self::new()
        }
    }

    pub fn last_frame_id(&self) -> Option<&str> {
        self.checkpoint.last_frame_id.as_deref()
    }

    pub fn reconnect_delay_ms(&self) -> Option<u64> {
        self.checkpoint.reconnect_delay_ms
    }

    pub fn take_error(&mut self) -> Option<anyhow::Error> {
        self.pending_error.take()
    }

    pub(crate) fn defer_error(&mut self, error: anyhow::Error) {
        self.stopped = true;
        self.pending_error = Some(error);
    }
}

#[cfg(test)]
mod tests;
