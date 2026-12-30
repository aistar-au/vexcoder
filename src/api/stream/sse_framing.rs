use super::provider::ProviderStreamItem;
use super::{
    ChatCompatPayload, IngressPayload, MAX_SSE_BUFFER_BYTES, StreamError, StreamOutputMode,
    StreamParser, strict_json,
};
use crate::runtime::RuntimeEnvelope;
use anyhow::Result;
use serde_json::Value;

/// Only the unfinished record is buffered. A single HTTP read may contain
/// arbitrarily many complete records. Count original bytes before folding CRLF.
#[derive(Default)]
pub(super) struct SseRecords {
    bytes: Vec<u8>,
    line_end: Option<usize>,
    after_cr: bool,
    consumed_record: bool,
}

impl SseRecords {
    fn next(&mut self, input: &mut &[u8]) -> Result<Option<Vec<u8>>> {
        while let Some((&byte, rest)) = input.split_first() {
            *input = rest;
            if self.after_cr && byte == b'\n' {
                self.after_cr = false;
                if self.line_end.is_some() {
                    self.bytes.push(byte);
                }
                continue;
            }
            self.after_cr = byte == b'\r';
            if matches!(byte, b'\r' | b'\n') {
                if let Some(end) = self.line_end.take() {
                    let mut frame = std::mem::take(&mut self.bytes);
                    frame.truncate(end);
                    if !self.consumed_record && frame.starts_with(b"\xef\xbb\xbf") {
                        frame.drain(..3);
                    }
                    self.consumed_record = true;
                    return Ok(Some(frame));
                }
                self.line_end = Some(self.bytes.len());
            } else {
                self.line_end = None;
                if self.bytes.len() >= MAX_SSE_BUFFER_BYTES {
                    return Err(StreamError::Overflow.into());
                }
            }
            self.bytes.push(byte);
        }
        Ok(None)
    }

    pub(super) fn incomplete(&self) -> bool {
        self.bytes.iter().any(|b| !b.is_ascii_whitespace())
    }
}

impl StreamParser {
    pub fn process_sse_frame(
        &mut self,
        frame_kind: &str,
        data: &str,
    ) -> Result<Vec<RuntimeEnvelope>> {
        if let Some(error) = self.take_error() {
            return Err(error);
        }
        if self.protocol_stream_terminated() {
            return Ok(Vec::new());
        }
        if data.len() > MAX_SSE_BUFFER_BYTES {
            self.stopped = true;
            return Err(StreamError::Overflow.into());
        }
        self.decode_frame_payload(frame_kind, data)
            .inspect_err(|_| self.stopped = true)
    }

    /// A rejection after accepted frames is returned on the next call (or
    /// finish). The production stream drains its pending queue before it.
    pub fn process(&mut self, chunk: &[u8]) -> Result<Vec<RuntimeEnvelope>> {
        let mut frames = Vec::new();
        self.process_into(chunk, &mut frames);
        if frames.is_empty()
            && let Some(error) = self.take_error()
        {
            return Err(error);
        }
        Ok(frames)
    }

    pub(crate) fn process_into(
        &mut self,
        mut input: &[u8],
        accepted: &mut impl Extend<RuntimeEnvelope>,
    ) {
        while !self.protocol_stream_terminated() {
            let record = self.records.next(&mut input).and_then(|frame| {
                frame
                    .map(|bytes| self.parse_sse_frame_bytes(&bytes))
                    .transpose()
            });
            match record {
                Ok(Some(frames)) => accepted.extend(frames),
                Ok(None) => break,
                Err(error) => self.defer_error(error),
            }
        }
    }

    fn parse_sse_frame_bytes(&mut self, frame: &[u8]) -> Result<Vec<RuntimeEnvelope>> {
        let text =
            std::str::from_utf8(frame).map_err(|_| StreamError::InvalidRecord("invalid UTF-8"))?;
        let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut frame_kind = "";
        let mut data_lines = Vec::new();
        let mut id = None;
        let mut retry = None;
        for line in normalised.split('\n') {
            let (name, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match name {
                "event" => frame_kind = value,
                "data" => data_lines.push(value),
                "id" if !value.contains('\0') => id = Some(value),
                "retry" if value.bytes().all(|b| b.is_ascii_digit()) => {
                    if let Ok(ms) = value.parse::<u64>() {
                        retry = Some(ms);
                    }
                }
                _ => {}
            }
        }
        if data_lines.is_empty() && normalised.lines().any(looks_like_raw_json_payload) {
            return Err(StreamError::InvalidRecord("missing SSE data field").into());
        }
        let frames = self.decode_frame_payload(frame_kind, &data_lines.join("\n"))?;
        if let Some(id) = id {
            self.checkpoint.last_frame_id = Some(id.into());
        }
        if let Some(ms) = retry {
            self.checkpoint.reconnect_delay_ms = Some(ms);
        }
        Ok(frames)
    }

    fn decode_frame_payload(
        &mut self,
        frame_kind: &str,
        json_data: &str,
    ) -> Result<Vec<RuntimeEnvelope>> {
        if json_data.is_empty() {
            return Ok(Vec::new());
        }
        if json_data == "[DONE]" {
            return self
                .adapt_protocol_payload(IngressPayload::ChatCompat(ChatCompatPayload::Done));
        }
        let value = strict_json::transport(json_data).map_err(|err| {
            if err.is_data() {
                StreamError::DuplicateKey(err)
            } else {
                StreamError::Json(err)
            }
        })?;
        if strict_json::claims_envelope(&value) {
            if self.output_mode == StreamOutputMode::ProtocolAdapter {
                return Err(StreamError::Mixed.into());
            }
            if json_data.len() > crate::wire::MAX_FRAME_BYTES {
                return Err(StreamError::EnvelopeTooLarge.into());
            }
            return self.accept_envelope(value);
        }
        if self.output_mode == StreamOutputMode::RuntimeEnvelope {
            return Err(StreamError::Mixed.into());
        }
        // A provider failure takes precedence over any apparent call finish.
        // Keep typed errors on the existing Messages path.
        let typed_error = value.get("type").and_then(Value::as_str) == Some("error");
        if !typed_error && (value.get("error").is_some() || frame_kind == "error") {
            return Err(StreamError::InvalidRecord("provider reported an error").into());
        }
        let payload = if frame_kind == "ping" && !typed_error {
            IngressPayload::Provider(Box::new(ProviderStreamItem::Ping))
        } else if value.get("type").is_some() {
            let item = decode_provider(value, frame_kind, json_data)?;
            if matches!(item, ProviderStreamItem::Unknown) {
                return Err(StreamError::UnknownProviderEvent.into());
            }
            IngressPayload::Provider(Box::new(item))
        } else if ["choices", "usage", "prompt_progress", "timings"]
            .iter()
            .any(|key| value.get(key).is_some())
        {
            IngressPayload::ChatCompat(ChatCompatPayload::Chunk(Box::new(decode_provider(
                value, frame_kind, json_data,
            )?)))
        } else {
            return Err(StreamError::InvalidRecord("unrecognized stream payload").into());
        };
        self.adapt_protocol_payload(payload)
    }

    fn accept_envelope(&mut self, value: Value) -> Result<Vec<RuntimeEnvelope>> {
        crate::wire::validate(&value).map_err(StreamError::Schema)?;
        let envelope = serde_json::from_value(value).map_err(StreamError::InvalidValue)?;
        self.checkpoint
            .cursor
            .accept(&envelope)
            .map_err(StreamError::Order)?;
        self.output_mode = StreamOutputMode::RuntimeEnvelope;
        Ok(vec![envelope])
    }
}

fn decode_provider<T: serde::de::DeserializeOwned>(
    value: Value,
    frame_kind: &str,
    data: &str,
) -> Result<T> {
    serde_json::from_value(value).map_err(|err| {
        super::super::logging::emit_sse_parse_error(
            (!frame_kind.is_empty()).then_some(frame_kind),
            data,
            &err,
        );
        StreamError::InvalidRecord("malformed provider stream frame").into()
    })
}

fn looks_like_raw_json_payload(text: &str) -> bool {
    let text = text.trim();
    text == "[DONE]" || text.starts_with(['{', '['])
}
