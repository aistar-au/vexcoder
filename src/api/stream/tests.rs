use super::{MAX_SSE_BUFFER_BYTES, StreamParser};
use crate::runtime::RuntimeSignal;

mod messages_v1;
mod wire;

#[test]
fn stream_parser_ignores_ping_frames() {
    let frames = StreamParser::new()
        .process(b"event: ping\ndata: {\"type\":\"ping\"}\n\n")
        .unwrap();
    assert!(frames.is_empty());
}

#[test]
fn stream_parser_chat_compat_yields_metadata_and_text_delta() {
    let mut parser = StreamParser::new();
    let mut frames = parser
        .process(br#"data: {"id":"c1","object":"chat.completion.chunk","created":1741730100,"model":"m","choices":[{"index":0,"delta":{"role":"assistant","content":"hello"},"finish_reason":null}]}

"#)
        .unwrap();
    assert!(frames.iter().any(|e| matches!(
        &e.signal,
        RuntimeSignal::ServerMetadata { metadata }
            if metadata.object.as_deref() == Some("chat.completion.chunk")
    )));
    frames.extend(parser.finish().unwrap());
    assert!(frames.iter().any(|e| matches!(
        &e.signal,
        RuntimeSignal::TranscriptBlockDelta { delta, .. } if delta == "hello"
    )));
}

#[test]
fn stream_parser_returns_error_on_buffer_overflow() {
    let mut parser = StreamParser::new();
    let big = vec![b'x'; MAX_SSE_BUFFER_BYTES + 1];
    let error = parser.process(&big).unwrap_err();
    assert_eq!(
        error.to_string().split(':').next(),
        Some("sse_buffer_overflow")
    );
    assert!(parser.process(b"still-overflowed").unwrap().is_empty());
    assert!(parser.finish().unwrap().is_empty());
}

#[test]
fn stream_parser_returns_error_on_unparseable_frame() {
    let err = StreamParser::new()
        .process(b"data: not-json\n\n")
        .unwrap_err();
    assert!(err.to_string().starts_with("sse_parse_error"));
}

#[test]
fn turn_without_pulse_is_rejected_before_protocol_fallback() {
    let mut normalizer = crate::runtime::json_handoff::RuntimeEnvelopeNormalizer::new("legacy");
    let mut frame = serde_json::to_value(normalizer.start_pulse(1, None).unwrap()).unwrap();
    frame["turn"] = frame.as_object_mut().unwrap().remove("pulse").unwrap();
    let error =
        serde_json::from_value::<crate::runtime::RuntimeEnvelope>(frame.clone()).unwrap_err();
    assert!(error.to_string().contains("missing field `pulse`"));
    let err = StreamParser::new()
        .process_sse_frame("", &frame.to_string())
        .unwrap_err();
    assert!(err.to_string().starts_with("invalid_runtime_envelope"));
}
