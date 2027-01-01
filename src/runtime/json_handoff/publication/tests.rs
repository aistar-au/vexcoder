use super::*;
use crate::api::stream::StreamParser;
use serde_json::{Value, json};

mod argument_parity;

fn writer(task: &str) -> RuntimeEnvelopeNormalizer {
    RuntimeEnvelopeNormalizer::new_with_delta_accumulator(
        task,
        Arc::new(DeltaAccumulator::new(8 * MAX_ARGUMENT_BYTES)),
    )
}

fn call(index: usize, id: &str, name: &str, input: Value) -> UiUpdate {
    UiUpdate::StreamBlockStart {
        index,
        block: StreamBlock::ToolCall {
            id: id.into(),
            name: name.into(),
            input,
            status: ToolStatus::Pending,
        },
    }
}

fn text(index: usize, content: &str) -> UiUpdate {
    UiUpdate::StreamBlockStart {
        index,
        block: StreamBlock::FinalText {
            content: content.into(),
        },
    }
}

fn update(writer: &mut RuntimeEnvelopeNormalizer, update: UiUpdate) -> Vec<RuntimeEnvelope> {
    writer.publish_update(update).unwrap()
}

#[test]
fn remapped_text_never_consumes_a_private_tool_index() {
    let mut w = writer("indices");
    w.start_pulse(1, None).unwrap();
    update(&mut w, call(0, "call", "read_file", json!({})));
    let frames = update(&mut w, text(7, "visible"));
    assert_eq!(frames.len(), 2);
    assert!(matches!(
        frames[0].signal,
        RuntimeSignal::TranscriptBlockStart { index: 0, .. }
    ));
    assert!(
        matches!(&frames[1].signal,RuntimeSignal::TranscriptBlockDelta{index:0,delta} if delta=="visible")
    );
    assert_eq!(
        w.publish_update(text(7, "duplicate")),
        Err(OrderError::Correlation)
    );
    let frames = update(&mut w, UiUpdate::StreamBlockComplete { index: 7 });
    assert!(matches!(
        frames[0].signal,
        RuntimeSignal::TranscriptBlockComplete { index: 0 }
    ));
    let frames = update(
        &mut w,
        UiUpdate::StreamBlockDelta {
            index: 0,
            delta: r#"{"path":"a.rs"}"#.into(),
        },
    );
    assert!(
        matches!(&frames[0].signal,RuntimeSignal::ToolCallArgumentsDelta{tool_call_id, ..} if tool_call_id=="tx_1_0001")
    );
    assert!(update(&mut w, UiUpdate::StreamBlockComplete { index: 0 }).is_empty());
    let frames = update(&mut w, text(7, "later round"));
    assert!(matches!(
        frames[0].signal,
        RuntimeSignal::TranscriptBlockStart { index: 1, .. }
    ));
    w.emit_cancelled(Default::default()).unwrap();
}

#[test]
fn invalid_or_exhausted_start_preserves_previous_text_and_counters() {
    let mut w = writer("prior");
    w.start_pulse(1, None).unwrap();
    update(
        &mut w,
        call(0, "existing", "read_file", json!({"path":"a.rs"})),
    );
    update(&mut w, UiUpdate::StreamBlockComplete { index: 0 });
    update(&mut w, UiUpdate::StreamDelta("before".into()));
    let seq = w.next_seq;
    for invalid in [
        call(1, "existing", "read_file", json!({})),
        call(1, "next", "bad name", json!({})),
        call(1, "next", "read_file", Value::Null),
        call(1, "next", "read_file", json!(["a".repeat(TEXT_BYTES)])),
    ] {
        assert!(w.publish_update(invalid).is_err());
        assert_eq!(w.next_seq, seq);
        assert_eq!(w.tool_id_counter.load(Ordering::SeqCst), 1);
        assert_eq!(w.pending_tool_calls.len(), 1);
        assert_eq!(w.open_final_text_block, Some(0));
    }
    w.tool_id_counter.store(u32::MAX, Ordering::SeqCst);
    assert_eq!(
        w.publish_update(call(1, "next", "read_file", json!({}))),
        Err(OrderError::Exhausted)
    );
    let continued = update(&mut w, UiUpdate::StreamDelta(" after".into()));
    assert_eq!(continued.len(), 1);
    assert_eq!(continued[0].seq, seq);
    assert!(
        matches!(&continued[0].signal, RuntimeSignal::TranscriptBlockDelta{index:0,delta} if delta==" after")
    );
    w.emit_cancelled(Default::default()).unwrap();
}

#[test]
fn oversize_delta_is_rejected_before_it_can_close_text_or_start_a_call() {
    // The task ID occurs twice on start, then a third time in the parent.
    let mut w = writer(&"x".repeat(44 * 1024));
    w.start_pulse(1, None).unwrap();
    update(&mut w, UiUpdate::StreamDelta("before".into()));
    let seq = w.next_seq;
    let invalid = call(
        1,
        "next",
        "read_file",
        json!({"path":"a".repeat(2*TEXT_BYTES)}),
    );
    assert_eq!(w.publish_update(invalid), Err(OrderError::InvalidFrame));
    assert_eq!(w.next_seq, seq);
    assert_eq!(w.open_final_text_block, Some(0));
    assert!(w.pending_tool_calls.is_empty());
    assert_eq!(w.tool_id_counter.load(Ordering::SeqCst), 0);
    assert!(
        w.delta_accumulator()
            .unwrap()
            .snapshot()
            .lock()
            .unwrap()
            .is_empty()
    );
    w.emit_cancelled(Default::default()).unwrap();
}

#[test]
fn escaped_argument_bytes_round_trip_at_one_mib_and_next_byte_is_refused() {
    let mut w = writer("boundary");
    let mut frames = vec![w.start_pulse(65_535, None).unwrap()];
    let unit = "é🌱\"\\\n";
    let overhead = json!({"content":"","path":"a.rs"}).to_string().len();
    let unit_bytes = serde_json::to_string(unit).unwrap().len() - 2;
    let (n, remainder) = (
        (MAX_ARGUMENT_BYTES - overhead) / unit_bytes,
        (MAX_ARGUMENT_BYTES - overhead) % unit_bytes,
    );
    let content = unit.repeat(n) + &"z".repeat(remainder);
    let input = json!({"content":content,"path":"a.rs"});
    let encoded = input.to_string();
    assert_eq!(encoded.len(), MAX_ARGUMENT_BYTES);
    let over = json!({"content":format!("{content}!"),"path":"a.rs"});
    assert_eq!(over.to_string().len(), MAX_ARGUMENT_BYTES + 1);
    assert_eq!(
        w.publish_update(call(1, "write", "write_file", over)),
        Err(OrderError::InvalidFrame)
    );
    assert_eq!(w.next_seq, 2);
    assert!(w.pending_tool_calls.is_empty());
    frames.extend(update(
        &mut w,
        call(1, "write", "write_file", input.clone()),
    ));
    let mut fold = String::new();
    assert!(
        matches!(&frames[1].signal, RuntimeSignal::ToolCallStarted{tool_call_id,arguments,..}
        if tool_call_id=="tx_1_ffff" && arguments == &json!({}))
    );
    for frame in &frames[2..] {
        assert_eq!(frame.parent_frame_id.as_ref(), Some(&frames[1].frame_id));
        let RuntimeSignal::ToolCallArgumentsDelta {
            tool_call_id,
            arguments: None,
            delta,
            invalid_json: false,
            ..
        } = &frame.signal
        else {
            panic!("invalid delta shape")
        };
        assert_eq!(tool_call_id, "tx_1_ffff");
        fold.push_str(delta);
    }
    assert_eq!(fold.as_bytes(), encoded.as_bytes());
    assert_eq!(w.pending_tool_calls["write"].arguments, input);
    frames.extend(update(&mut w, UiUpdate::StreamBlockComplete { index: 1 }));
    frames.extend(update(
        &mut w,
        UiUpdate::StreamBlockStart {
            index: 2,
            block: StreamBlock::ToolResult {
                tool_call_id: "write".into(),
                output: "ok".into(),
                is_error: false,
                evidence: None,
            },
        },
    ));
    frames.extend(update(&mut w, UiUpdate::StreamBlockComplete { index: 2 }));
    frames.extend(update(&mut w, UiUpdate::PulseComplete));
    let mut parser = StreamParser::new();
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.seq, index as u64 + 1);
        let data = serde_json::to_string(frame).unwrap();
        assert!(data.len() <= crate::wire::MAX_FRAME_BYTES);
        let parsed = parser.process_sse_frame("", &data).unwrap();
        assert_eq!(parsed.as_slice(), std::slice::from_ref(frame));
    }
    parser.finish().unwrap();
    w.start_pulse(65_536, None).unwrap();
    let next = update(&mut w, call(1, "write", "write_file", json!({})));
    assert!(
        matches!(&next[0].signal,RuntimeSignal::ToolCallStarted{tool_call_id,..} if tool_call_id=="tx_2_0000")
    );
}

#[test]
fn public_text_chunks_preserve_unicode_and_reject_an_oversized_batch_atomically() {
    let mut w = writer("text");
    w.start_pulse(1, None).unwrap();
    let content = "x".repeat(TEXT_BYTES - 1) + &"🌱\u{1}".repeat(TEXT_BYTES);
    let frames = update(&mut w, text(7, &content));
    let mut folded = String::new();
    for frame in &frames[1..] {
        let RuntimeSignal::TranscriptBlockDelta { index: 0, delta } = &frame.signal else {
            panic!("invalid text delta");
        };
        assert!(delta.len() <= TEXT_BYTES);
        assert!(serde_json::to_vec(frame).unwrap().len() <= crate::wire::MAX_FRAME_BYTES);
        folded.push_str(delta);
    }
    assert_eq!(folded, content);
    let mut w = writer(&"x".repeat(44 * 1024));
    w.start_pulse(1, None).unwrap();
    update(&mut w, UiUpdate::StreamDelta("open".into()));
    let seq = w.next_seq;
    let invalid = "x".repeat(TEXT_BYTES) + &"\u{1}".repeat(TEXT_BYTES);
    assert_eq!(
        w.publish_update(text(0, &invalid)),
        Err(OrderError::InvalidFrame)
    );
    assert_eq!(w.next_seq, seq);
    assert_eq!(w.open_final_text_block, Some(0));
    assert!(w.published_blocks.is_empty());
    assert_eq!(w.next_synthetic_block_index, 1);
}
