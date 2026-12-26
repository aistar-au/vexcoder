use super::*;
use crate::api::stream::StreamParser;
use crate::runtime::json_handoff::RuntimeEnvelopeNormalizer;

fn frame(pulse: u32, seq: u64, signal: Value) -> Value {
    json!({"version":1,"task_id":"t","pulse":pulse,"seq":seq,
        "frame_id":format!("evt:t:{pulse}:{seq}"), "source":"runtime",
        "emitted_at":"2026-12-26T03:04:05.000Z","signal":signal})
}

pub(super) fn ordered() -> Vec<Value> {
    let mut rows = vec![];
    for pulse in 1..=2 {
        let id = format!("tx_{pulse}_{pulse:04x}");
        for (n,signal) in [
            json!({"type":"pulse_start"}),
            json!({"type":"transcript_block_start","index":0,"block":{"type":"final_text","content":""}}),
            json!({"type":"transcript_block_delta","index":0,"delta":"é🌱"}),
            json!({"type":"transcript_block_complete","index":0}),
            json!({"type":"tool_call_started","tool_call_id":id,"tool_name":"read_file","arguments":{},"status":"pending","started_at":"2026-12-26T03:04:05Z"}),
            json!({"type":"tool_call_arguments_delta","tool_call_id":id,"status":"pending","invalid_json":false,"delta":"{\"path\":\"a.rs\"}"}),
            json!({"type":"tool_call_completed","tool_call_id":id,"status":"complete","completed_at":"2026-12-26T03:04:06Z","output":"ok"}),
            json!({"type":"pulse_end","status":"completed","changed_files":[]}),
        ].into_iter().enumerate(){
            let mut v=frame(pulse,n as u64+1,signal);
            if matches!(n,5|6){v["parent_frame_id"]=json!(format!("evt:t:{pulse}:5"));}
            rows.push(v);
        }
    }
    rows
}

fn sse(rows: &[Value]) -> String {
    rows.iter().map(|row| format!("data: {row}\n\n")).collect()
}

// Keep raw records through both readers. Converting to Value here would
// erase duplicate keys even when both values are identical.
pub(super) fn decisions(rows: &[Value]) -> Value {
    let mutate = |index: usize, key: &str, value: Value| {
        let mut row = rows[index].clone();
        row[key] = value;
        row.to_string()
    };
    let first = rows[0].to_string();
    let mut other = rows[1].clone();
    other["task_id"] = json!("u");
    other["frame_id"] = json!("evt:u:1:2");
    let mut cases = serde_json::Map::new();
    for (key, n, raw, expected) in [
        ("date", 0, first.clone(), true),
        (
            "bad_date",
            0,
            mutate(0, "emitted_at", json!("bad-date")),
            false,
        ),
        (
            "duplicate",
            0,
            first.replacen('{', r#"{"seq":1,"#, 1),
            false,
        ),
        (
            "nested_duplicate",
            4,
            rows[4].to_string().replace(
                r#""arguments":{}"#,
                r#""arguments":{"path":"a","p\u0061th":"a"}"#,
            ),
            false,
        ),
        ("gap", 1, rows[2].to_string(), false),
        (
            "future_parent",
            1,
            mutate(1, "parent_frame_id", json!("evt:t:1:4")),
            false,
        ),
        ("mixed_task", 1, other.to_string(), false),
        ("second_pulse", 8, rows[8].to_string(), true),
        (
            "provider",
            0,
            json!({"choices":[],"detail":rows[0]}).to_string(),
            true,
        ),
    ] {
        let mut parser = StreamParser::new();
        assert_eq!(parser.process(sse(&rows[..n]).as_bytes()).unwrap().len(), n);
        let checkpoint = parser.checkpoint();
        let accepted = parser.process_sse_frame("", &raw).is_ok();
        assert_eq!(accepted, expected, "{key}");
        if key == "provider" {
            assert!(parser.checkpoint().is_none());
        }
        let record = format!("data: {raw}\n\n");
        for i in 0..=record.len() {
            let mut split = checkpoint
                .clone()
                .map(StreamParser::resume)
                .unwrap_or_default();
            let (left, right) = record.as_bytes().split_at(i);
            let result = split.process(left).and_then(|_| split.process(right));
            assert_eq!(result.is_ok(), accepted, "{key} at {i}");
        }
        cases.insert(
            key.into(),
            json!({"prefix":n, "raw":raw, "accepted":accepted}),
        );
    }
    Value::Object(cases)
}

#[tokio::test]
async fn plan_03_wire() {
    let rows = ordered();
    let encoded = sse(&rows);
    // Split each raw record at every byte (including UTF-8), resuming from
    // the accepted prefix, so the cost is linear in the number of frames.
    let mut source = StreamParser::new();
    for row in &rows {
        let item = sse(std::slice::from_ref(row));
        for boundary in 0..=item.len() {
            let mut parser = source
                .checkpoint()
                .map(StreamParser::resume)
                .unwrap_or_default();
            let (a, b) = item.as_bytes().split_at(boundary);
            let mut accepted = parser.process(a).unwrap();
            accepted.extend(parser.process(b).unwrap());
            assert_eq!(serde_json::to_value(accepted).unwrap(), json!([row]));
        }
        assert_eq!(source.process(item.as_bytes()).unwrap().len(), 1);
    }
    source.finish().unwrap();
    let mut whole = StreamParser::new();
    assert_eq!(whole.process(encoded.as_bytes()).unwrap().len(), rows.len());
    whole.finish().unwrap();

    let bad = sse(&[rows[0].clone(), rows[2].clone(), rows[1].clone()]);
    for i in 0..=bad.len() {
        let (left, right) = bad.as_bytes().split_at(i);
        let mut parser = StreamParser::new();
        let (mut accepted, mut errors) = (vec![], 0);
        for chunk in [left, right, &[], &[]] {
            match parser.process(chunk) {
                Ok(frames) => accepted.extend(frames),
                Err(error) => {
                    assert!(
                        error.to_string().contains("invalid_runtime_envelope"),
                        "{error}"
                    );
                    errors += 1;
                }
            }
        }
        assert_eq!(errors, 1);
        assert_eq!(serde_json::to_value(accepted).unwrap(), json!([rows[0]]));
        assert!(parser.finish().unwrap().is_empty());
    }
    for (n, key, replacement) in [
        (0, "emitted_at", json!("bad-date")),
        (0, "version", json!(2)),
        (0, "turn", json!(1)),
        (
            0,
            "signal",
            json!({"type":"history_removed","before":4,"after":3}),
        ),
        (0, "signal", json!({"type":"unknown"})),
        (0, "pulse", json!("1")),
        (0, "extra", json!(true)),
        (1, "parent_frame_id", json!("evt:t:1:4")),
        (1, "task_id", json!("different")),
        (1, "signal", rows[2]["signal"].clone()),
        (2, "signal", rows[1]["signal"].clone()),
        (4, "signal", rows[1]["signal"].clone()),
        (4, "signal", rows[2]["signal"].clone()),
        (4, "signal", rows[3]["signal"].clone()),
        (1, "signal", rows[6]["signal"].clone()),
        (6, "parent_frame_id", json!("evt:t:1:1")),
        (8, "signal", rows[7]["signal"].clone()),
    ] {
        let mut bad = rows[n].clone();
        bad[key] = replacement;
        let mut parser = StreamParser::new();
        parser.process(sse(&rows[..n]).as_bytes()).unwrap();
        assert!(
            parser.process_sse_frame("", &bad.to_string()).is_err(),
            "{bad}"
        );
    }
    let mut legacy = rows[4].clone();
    legacy["signal"]["tool_call_id"] = json!(format!("tx_{}", "a".repeat(32)));
    assert!(crate::wire::validate(&legacy).is_err());
    let mut no_date = rows[0].clone();
    no_date.as_object_mut().unwrap().remove("emitted_at");
    assert!(crate::wire::validate(&no_date).is_err());
    let mut invalid = rows[0].clone();
    invalid["emitted_at"] = json!("bad-date");
    assert!(
        crate::wire::validate(&invalid)
            .unwrap_err()
            .to_string()
            .contains("$.emitted_at")
    );

    let mut normalizer = RuntimeEnvelopeNormalizer::new("t");
    for pulse in 1..=2 {
        assert_eq!(normalizer.start_pulse(pulse, None).unwrap().seq, 1);
        assert_eq!(
            normalizer.emit_cancelled(Default::default()).unwrap()[0].seq,
            2
        );
    }
    invalid_commands().await;
}

async fn invalid_commands() {
    let router = build_router(Config::default_for_tui());
    let post = |path: &'static str, media: &'static str, body: String| {
        router.clone().oneshot(
            Request::post(path)
                .header(CONTENT_TYPE, media)
                .body(Body::from(body))
                .unwrap(),
        )
    };
    let rows = [
        (
            "/v1/pulses",
            r#"{"type":"submit_input","request_id":"r","input":"q","task_id":""}"#,
        ),
        (
            "/v1/pulses",
            r#"{"type":"submit_input","request_id":"r","input":"q","version":1}"#,
        ),
        (
            "/v1/pulses",
            r#"{"type":"submit_input","request_id":"r","input":"q","input":"y"}"#,
        ),
        (
            "/v1/interrupt",
            r#"{"type":"submit_input","request_id":"r","input":"q"}"#,
        ),
        (
            "/v1/interrupt",
            r#"{"type":"interrupt","request_id":"","task_id":"t"}"#,
        ),
        (
            "/v1/approve",
            r#"{"type":"approve_capability","task_id":"t","request_id":"r","capability":"read","scope":"always"}"#,
        ),
        (
            "/v1/approve",
            r#"{"type":"deny_capability","task_id":"t","request_id":"r","capability":"read","scope":"once"}"#,
        ),
        (
            "/v1/approve",
            r#"{"type":"deny_capability","task_id":"t","request_id":"r","capability":"read","repository_scope":null}"#,
        ),
    ];
    for (path, body) in rows {
        assert_eq!(
            post(path, "application/json", body.into())
                .await
                .unwrap()
                .status(),
            400,
            "{body}"
        );
    }
    let interrupt = r#"{"type":"interrupt","request_id":"r","task_id":"t"}"#;
    for (media, size, status) in [
        ("text/plain", 128, 415),
        ("application/json", 1 << 20, 404),
        ("application/json", (1 << 20) + 1, 413),
    ] {
        // RFC 8259 §2 permits trailing JSON whitespace. Keep the command
        // identical across the router limit without enlarging a model prompt.
        let padded = interrupt.to_owned() + &" ".repeat(size - interrupt.len());
        assert_eq!(
            post("/v1/interrupt", media, padded).await.unwrap().status(),
            status
        );
    }
}
