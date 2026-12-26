use super::*;
use serde_json::{Value, json};

#[test]
fn exhausted_order_reserves_each_close_then_failure_and_end() {
    let mut cursor = EnvelopeCursor {
        task_id: "task".into(),
        pulse: 1,
        seq: u64::MAX - 7,
        ..Default::default()
    };
    let envelope = |remaining: u64, signal: Value| -> RuntimeEnvelope {
        let seq = u64::MAX - remaining;
        serde_json::from_value(json!({
            "version":1,"task_id":"task","pulse":1,"seq":seq,
            "frame_id":format!("evt:task:1:{seq}"),"source":"runtime",
            "emitted_at":"2026-04-25T02:20:30Z","signal":signal
        }))
        .unwrap()
    };
    let call = |id| {
        json!({"type":"tool_call_started","tool_call_id":id,"tool_name":"read_file",
        "arguments":{},"status":"pending","started_at":"2026-04-25T02:20:30Z"})
    };
    let block = |index| {
        json!({"type":"transcript_block_start","index":index,
        "block":{"type":"final_text","content":""}})
    };
    let start = envelope(6, call("tx_1_0001"));
    cursor.accept(&start).unwrap();
    cursor.accept(&envelope(5, block(0))).unwrap();
    for signal in [
        block(1),
        call("tx_2_0001"),
        json!({"type":"transcript_line","line":"text"}),
    ] {
        assert!(cursor.accept(&envelope(4, signal)).is_err());
        assert_eq!(cursor.seq, u64::MAX - 5);
        assert_eq!(cursor.next_block, 1);
        assert_eq!(cursor.calls.len(), 1);
        assert_eq!(cursor.used_ids.len(), 1);
        assert_eq!(cursor.open_blocks.len(), 1);
    }
    cursor
        .accept(&envelope(
            4,
            json!({"type":"transcript_block_complete","index":0}),
        ))
        .unwrap();
    let mut failed = envelope(
        3,
        json!({"type":"tool_call_failed","tool_call_id":"tx_1_0001",
        "status":"error","completed_at":"2026-04-25T02:20:31Z","output":"cancelled"}),
    );
    failed.parent_frame_id = Some(start.frame_id);
    cursor.accept(&failed).unwrap();
    cursor
        .accept(&envelope(
            2,
            json!({"type":"error","code":"limit","message":"limit","recoverable":false}),
        ))
        .unwrap();
    let end = json!({"type":"pulse_end","status":"failed","changed_files":[]});
    assert!(cursor.accept(&envelope(0, end.clone())).is_err());
    cursor.accept(&envelope(1, end)).unwrap();
    assert_eq!(cursor.seq, u64::MAX - 1);
    cursor.finish().unwrap();
}
