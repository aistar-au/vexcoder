use super::*;
use bytes::Bytes;

#[tokio::test]
async fn eof_flushes_pulse_end_and_does_not_repoll_upstream() {
    let mut parser = StreamParser::new();
    let _ = parser.process(b"event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":15}}\n\n").unwrap();

    let polls = Arc::new(AtomicUsize::new(0));
    let polls_for_stream = Arc::clone(&polls);
    let upstream = stream::poll_fn(move |_| {
        if polls_for_stream.fetch_add(1, Ordering::SeqCst) == 0 {
            std::task::Poll::Ready(None)
        } else {
            panic!("upstream polled again after EOF")
        }
    });

    let mut state = SignalStreamState {
        upstream: Box::pin(upstream),
        parser,
        pending: VecDeque::new(),
        terminal_outcome: None,
        request_url: "https://example.test/sse".to_string(),
        request_id: "req-test-eof".to_string(),
        protocol_name: "messages-v1",
        started_at: Instant::now(),
        envelope_count: 0,
        tool_call_starts: 0,
        tool_call_completions: 0,
        tool_call_failures: 0,
        last_usage: None,
        final_status: None,
        summary_emitted: false,
    };

    let envelope = next_stream_item(&mut state).await.unwrap().unwrap();
    assert!(matches!(envelope.signal, RuntimeSignal::PulseEnd { .. }));
    assert!(next_stream_item(&mut state).await.unwrap().is_none());
    assert_eq!(polls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn chat_compat_done_finalizes_without_waiting_for_transport_eof() {
    let mut parser = StreamParser::new();
    let _ = parser.process(br#"data: {"id":"chatcmpl-1","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","content":"done"},"finish_reason":"stop"}]}

"#).unwrap();

    let polls = Arc::new(AtomicUsize::new(0));
    let polls_for_stream = Arc::clone(&polls);
    let upstream = stream::poll_fn(move |_| {
        if polls_for_stream.fetch_add(1, Ordering::SeqCst) == 0 {
            std::task::Poll::Ready(Some(Ok(Bytes::from_static(b"data: [DONE]\n\n"))))
        } else {
            panic!("upstream polled again after chat-compatible [DONE]")
        }
    });

    let mut state = SignalStreamState {
        upstream: Box::pin(upstream),
        parser,
        pending: VecDeque::new(),
        terminal_outcome: None,
        request_url: "https://example.test/chat-completions".to_string(),
        request_id: "req-test-chat-done".to_string(),
        protocol_name: "chat-compat",
        started_at: Instant::now(),
        envelope_count: 0,
        tool_call_starts: 0,
        tool_call_completions: 0,
        tool_call_failures: 0,
        last_usage: None,
        final_status: None,
        summary_emitted: false,
    };

    let mut emitted = Vec::new();
    while let Some(envelope) = next_stream_item(&mut state).await.unwrap() {
        emitted.push(envelope);
    }

    assert!(
        emitted
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::PulseEnd { .. })),
        "chat-compatible [DONE] must flush PulseEnd; got {:?}",
        emitted.iter().map(|e| &e.signal).collect::<Vec<_>>()
    );
    assert_eq!(polls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn canonical_stream_drains_prefix_and_one_error_at_every_byte_split() {
    let start = r#"{"version":1,"task_id":"t","pulse":1,"seq":1,"frame_id":"evt:t:1:1","emitted_at":"2026-04-25T02:20:30Z","source":"runtime","signal":{"type":"pulse_start","input":"é"}}"#;
    let event = |seq| {
        format!(
            r#"{{"version":1,"task_id":"t","pulse":1,"seq":{seq},"frame_id":"evt:t:1:{seq}","emitted_at":"2026-04-25T02:20:30Z","source":"runtime","signal":{{"type":"pulse_end","status":"completed","changed_files":[]}}}}"#
        )
    };
    let wire = Bytes::from(format!(
        "\u{feff}id: accepted\r\nretry: 30\r\ndata: {start}\r\n\r\nid: rejected\r\nretry: 99\r\ndata: {}\r\n\r\nid: trailing\ndata: {}\n\n",
        event(3),
        event(2)
    ));
    for split in 0..=wire.len() {
        let mut chunks = [wire.slice(..split), wire.slice(split..)].into_iter();
        let upstream = stream::poll_fn(move |_| {
            std::task::Poll::Ready(Some(Ok(chunks.next().expect("read past invalid frame"))))
        });
        let mut state = SignalStreamState {
            upstream: Box::pin(upstream),
            parser: StreamParser::new(),
            pending: VecDeque::new(),
            terminal_outcome: None,
            request_url: "https://example.test/sse".to_string(),
            request_id: "gap".to_string(),
            protocol_name: "messages-v1",
            started_at: Instant::now(),
            envelope_count: 0,
            tool_call_starts: 0,
            tool_call_completions: 0,
            tool_call_failures: 0,
            last_usage: None,
            final_status: None,
            summary_emitted: false,
        };
        let first = next_stream_item(&mut state).await.unwrap().unwrap();
        assert_eq!(first, serde_json::from_str(start).unwrap());
        let error = next_stream_item(&mut state).await.unwrap_err();
        assert!(
            error.to_string().starts_with("invalid_runtime_envelope"),
            "{error}"
        );
        assert!(next_stream_item(&mut state).await.unwrap().is_none());
        assert_eq!(state.envelope_count, 1);
        assert_eq!(state.parser.last_frame_id(), Some("accepted"));
        assert_eq!(state.parser.reconnect_delay_ms(), Some(30));
        let mut resumed = StreamParser::resume(state.parser.checkpoint().unwrap());
        assert_eq!(resumed.process_sse_frame("", &event(2)).unwrap()[0].seq, 2);
        assert!(resumed.finish().unwrap().is_empty());
    }
}
