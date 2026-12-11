use serde_json::{Value, json};

pub(super) fn signals() -> Vec<Value> {
    let call = "tx_1_1234";
    let at = "2026-12-11T00:00:00Z";
    let usage = json!({
        "input": 7, "output": 4, "estimated": false,
        "cache_creation_input": 2, "cache_read_input": 1
    });
    vec![
        json!({"type":"transcript_line","line":"fixture"}),
        json!({"type":"transcript_block_start","index":0,"block":{"type":"final_text","content":"fixture"}}),
        json!({"type":"transcript_block_delta","index":0,"delta":" content"}),
        json!({"type":"transcript_block_complete","index":0}),
        json!({"type":"tool_call_status_updated","tool_call_id":call,"status":"executing"}),
        json!({"type":"transcript_block_phase_updated","index":0,"phase":"final","streaming":false}),
        json!({"type":"tool_call_started","tool_call_id":call,"tool_name":"read_file","arguments":{},"status":"pending","started_at":at}),
        json!({"type":"tool_call_arguments_delta","tool_call_id":call,"delta":"{}","status":"executing","arguments":{},"invalid_json":false}),
        json!({"type":"tool_call_completed","tool_call_id":call,"status":"complete","completed_at":at,"output":"fixture result"}),
        json!({"type":"tool_call_failed","tool_call_id":"tx_2_1234","status":"error","completed_at":at,"output":"fixture error"}),
        json!({"type":"approval_request","capability":"read-file","scope":"once"}),
        json!({"type":"approval_resolved","capability":"read-file","scope":"once","approved":false}),
        json!({"type":"validation_result","passed":true,"outputs":[{"label":"fixture","exit_code":0,"stdout_tail":"","stderr_tail":""}]}),
        json!({"type":"server_metadata","metadata":{"object":"fixture"}}),
        json!({"type":"usage_updated","usage":usage}),
        json!({"type":"pulse_end","status":"completed","usage":usage,"changed_files":[]}),
        json!({"type":"error","code":"fixture_error","message":"fixture message","recoverable":true}),
        json!({"type":"max_turns_reached","max_turns":1}),
    ]
}
