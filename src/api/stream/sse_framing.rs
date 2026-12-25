use super::chat_compat::parse_chat_compat_chunk;
use super::provider::{ProviderApiStreamError, ProviderStreamItem};
use super::{IngressPayload, MAX_SSE_BUFFER_BYTES, StreamParser};
use crate::runtime::RuntimeEnvelope;
use anyhow::Result;
use std::sync::LazyLock;

static ENVELOPE_VALIDATOR: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    let schema = serde_json::from_str(include_str!("../../../schemas/runtime_envelope_v1.json"))
        .expect("committed v1 schema");
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&schema)
        .expect("valid v1 schema")
});

impl StreamParser {
    pub fn process_sse_frame(
        &mut self,
        frame_kind: &str,
        data: &str,
    ) -> Result<Vec<RuntimeEnvelope>> {
        self.decode_frame_payload((!frame_kind.is_empty()).then_some(frame_kind), data)
    }

    pub fn process(&mut self, chunk: &[u8]) -> Result<Vec<RuntimeEnvelope>> {
        if self.overflowed {
            return Ok(vec![self.sse_overflow_frame()]);
        }

        self.buffer.extend_from_slice(chunk);
        self.strip_utf8_bom_once();

        let mut frames = Vec::new();

        while let Some((pos, delim_len)) = self.find_sse_frame_delimiter() {
            if pos > MAX_SSE_BUFFER_BYTES {
                break;
            }
            let end = pos + delim_len;
            let frame_bytes = self.buffer[..pos].to_vec();
            self.buffer.drain(..end);
            frames.extend(self.parse_sse_frame_bytes(frame_bytes)?);
        }

        // The limit is for one frame. A piece may end one frame and begin the next, so only what is
        // left counts, without the line ends that may belong to a delimiter.
        let line_ends = self.buffer.iter().rev();
        let line_ends = line_ends.take_while(|byte| matches!(byte, b'\r' | b'\n'));
        if self.buffer.len() - line_ends.count() > MAX_SSE_BUFFER_BYTES {
            self.overflowed = true;
            frames.push(self.sse_overflow_frame());
        }

        Ok(frames)
    }

    fn parse_sse_frame_bytes(&mut self, frame_bytes: Vec<u8>) -> Result<Vec<RuntimeEnvelope>> {
        let frame_text = String::from_utf8(frame_bytes)?;
        let normalised_frame = normalise_sse_line_endings(&frame_text);
        let mut frame_kind = None;
        let mut data_lines = Vec::new();

        for line in normalised_frame.split('\n') {
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("event:") {
                frame_kind = Some(strip_single_leading_space(rest).to_string());
            } else if let Some(rest) = line.strip_prefix("data:") {
                data_lines.push(strip_single_leading_space(rest).to_string());
            } else if let Some(rest) = line.strip_prefix("id:") {
                let val = strip_single_leading_space(rest);
                if !val.contains('\0') {
                    self.last_frame_id = Some(val.to_string());
                }
            } else if line == "id" {
                self.last_frame_id = Some(String::new());
            } else if let Some(rest) = line.strip_prefix("retry:")
                && let Ok(ms) = strip_single_leading_space(rest).parse::<u64>()
            {
                self.reconnect_delay_ms = Some(ms);
            }
        }

        if data_lines.is_empty() {
            if sse_frame_without_data_should_error(&normalised_frame) {
                return Ok(vec![self.protocol_stream_error_envelope(
                    "sse_parse_error",
                    "received a non-SSE payload without a data field; raw JSON chunk streams are unsupported"
                        .to_string(),
                )]);
            }
            return Ok(Vec::new());
        }

        let json_data = data_lines.join("\n");

        self.decode_frame_payload(frame_kind.as_deref(), &json_data)
    }

    fn decode_frame_payload(
        &mut self,
        frame_kind: Option<&str>,
        json_data: &str,
    ) -> Result<Vec<RuntimeEnvelope>> {
        if json_data.is_empty() {
            return Ok(Vec::new());
        }

        let parsed = serde_json::from_str::<serde_json::Value>(json_data);
        if let Ok(value) = &parsed {
            // Only top-level markers claim the envelope protocol. Tool content stays opaque.
            if [
                "version",
                "task_id",
                "pulse",
                "turn",
                "seq",
                "frame_id",
                "signal",
                "parent_frame_id",
                "emitted_at",
            ]
            .iter()
            .any(|key| value.get(key).is_some())
            {
                if ENVELOPE_VALIDATOR.is_valid(value)
                    && let Ok(envelope) = serde_json::from_str::<RuntimeEnvelope>(json_data)
                    && self
                        .canonical_cursor
                        .as_ref()
                        .is_none_or(|(task, pulse, seq)| {
                            envelope.task_id == *task
                                && ((envelope.pulse == *pulse && envelope.seq > *seq)
                                    || (envelope.pulse > *pulse
                                        && envelope.seq == 1
                                        && matches!(
                                            envelope.signal,
                                            crate::runtime::RuntimeSignal::PulseStart { .. }
                                        )))
                        })
                {
                    self.canonical_cursor =
                        Some((envelope.task_id.clone(), envelope.pulse, envelope.seq));
                    return Ok(self.enter_runtime_envelope_mode(envelope));
                }
                return Ok(vec![self.protocol_stream_error_envelope(
                    "invalid_runtime_envelope",
                    "Invalid v1 envelope or stream correlation".into(),
                )]);
            }
            if frame_kind != Some("ping")
                && value.get("type").is_none()
                && !["choices", "usage", "prompt_progress", "timings"]
                    .iter()
                    .any(|k| value.get(k).is_some())
            {
                return Ok(vec![self.protocol_stream_error_envelope(
                    "sse_parse_error",
                    "Unrecognized stream payload".into(),
                )]);
            }
        }
        let payload = self.decode_protocol_frame(
            frame_kind,
            json_data,
            parsed.as_ref().is_ok_and(|v| v.get("type").is_some()),
        );
        Ok(self.adapt_protocol_payload(payload))
    }

    fn decode_protocol_frame(
        &mut self,
        frame_kind: Option<&str>,
        json_data: &str,
        typed: bool,
    ) -> IngressPayload {
        if frame_kind == Some("ping") {
            return IngressPayload::Provider(Box::new(ProviderStreamItem::Ping));
        }

        match serde_json::from_str::<ProviderStreamItem>(json_data) {
            Ok(ProviderStreamItem::Unknown) => {
                IngressPayload::Provider(Box::new(ProviderStreamItem::Error {
                    error: ProviderApiStreamError {
                        error_type: "unknown_provider_event".into(),
                        message: "Unsupported provider event".into(),
                    },
                }))
            }
            Ok(evt) => IngressPayload::Provider(Box::new(evt)),
            Err(messages_v1_error) => {
                if !typed && let Some(chat_compat_payload) = parse_chat_compat_chunk(json_data) {
                    IngressPayload::ChatCompat(chat_compat_payload)
                } else {
                    super::super::logging::emit_sse_parse_error(
                        frame_kind,
                        json_data,
                        &messages_v1_error,
                    );
                    IngressPayload::Provider(Box::new(ProviderStreamItem::Error {
                        error: ProviderApiStreamError {
                            error_type: "sse_parse_error".to_string(),
                            message: "Malformed provider stream frame".into(),
                        },
                    }))
                }
            }
        }
    }

    fn find_sse_frame_delimiter(&self) -> Option<(usize, usize)> {
        let mut index = 0;
        while index < self.buffer.len() {
            let Some(first_len) = sse_line_terminator_len(&self.buffer, index) else {
                index += 1;
                continue;
            };
            let next = index + first_len;
            if let Some(second_len) = sse_line_terminator_len(&self.buffer, next) {
                return Some((index, first_len + second_len));
            }
            index = next;
        }
        None
    }

    fn strip_utf8_bom_once(&mut self) {
        if self.bom_checked {
            return;
        }

        const UTF8_BOM: &[u8; 3] = b"\xEF\xBB\xBF";
        if self.buffer.starts_with(UTF8_BOM) {
            self.buffer.drain(..UTF8_BOM.len());
            self.bom_checked = true;
            return;
        }

        if self.buffer.is_empty() {
            return;
        }

        let prefix_len = self.buffer.len().min(UTF8_BOM.len());
        if prefix_len == UTF8_BOM.len() || self.buffer[..prefix_len] != UTF8_BOM[..prefix_len] {
            self.bom_checked = true;
        }
    }

    fn sse_overflow_frame(&mut self) -> RuntimeEnvelope {
        self.protocol_stream_error_envelope(
            "sse_buffer_overflow",
            format!(
                "SSE intra-frame buffer exceeded {MAX_SSE_BUFFER_BYTES} bytes without a \
                 frame delimiter; the upstream stream may be malformed"
            ),
        )
    }

    pub fn last_frame_id(&self) -> Option<&str> {
        self.last_frame_id.as_deref()
    }

    pub fn reconnect_delay_ms(&self) -> Option<u64> {
        self.reconnect_delay_ms
    }
}

fn strip_single_leading_space(value: &str) -> &str {
    value.strip_prefix(' ').unwrap_or(value)
}

fn normalise_sse_line_endings(frame: &str) -> String {
    frame.replace("\r\n", "\n").replace('\r', "\n")
}

fn sse_frame_without_data_should_error(frame: &str) -> bool {
    frame
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(':'))
        .any(looks_like_raw_json_payload)
}

fn looks_like_raw_json_payload(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && (trimmed == "[DONE]"
            || ((trimmed.starts_with('{') || trimmed.starts_with('['))
                && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()))
}

fn sse_line_terminator_len(buffer: &[u8], index: usize) -> Option<usize> {
    match buffer.get(index) {
        Some(b'\n') => Some(1),
        Some(b'\r') => {
            if buffer.get(index + 1) == Some(&b'\n') {
                Some(2)
            } else {
                Some(1)
            }
        }
        _ => None,
    }
}
