use super::*;

fn told(request: &Value) -> Vec<(String, String)> {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|message| message["content"].as_array().into_iter().flatten())
        .filter(|block| block["type"] == "tool_result")
        .map(|block| {
            (
                block["tool_use_id"].as_str().unwrap().into(),
                block["content"].as_str().unwrap().into(),
            )
        })
        .collect()
}

#[tokio::test]
async fn carriage() {
    let f = fixtures().await;
    let bad = change(
        &f.scan_source,
        "    if ends && bytes[first..end].ends_with(b\"\\r\") {\n        end -= 1;\n    }\n",
        "",
    );
    // The valid patch changes a length condition. It never restores CR stripping.
    let applied = change(
        &bad,
        "bytes.len() <= MOST_SHOWN;",
        "bytes.len() <= MOST_SHOWN || bytes.len() == MOST_SHOWN + 1;",
    );
    assert_ne!(applied, f.scan_source);
    assert_eq!(f.carriage.responses.len(), 5);
    replay(
        f.carriage,
        &[(SCAN, &bad, &applied)],
        &f.support,
        &[(4, "apply_patch", Decision::Allow)],
        "completed",
        &[Complete, Complete, Complete, Complete],
    )
    .await;
}

#[tokio::test]
async fn boundary() {
    let f = fixtures().await;
    let bad = change(
        &f.pages_source,
        "            if !part.is_char_boundary(skipped) {\n                return false;\n            }\n",
        "",
    );
    assert_eq!(f.boundary.responses.len(), 7);
    replay(
        f.boundary,
        &[(PAGES, &bad, &bad)],
        &f.support,
        &[],
        "failed",
        &[
            Complete, Complete, Complete, Complete, Complete, Error, Error,
        ],
    )
    .await;
}

#[tokio::test]
async fn range() {
    use Decision::*;
    let f = fixtures().await;
    let bad = change(
        &f.pages_source,
        "first.saturating_add(most.max(1) - 1)",
        "first.saturating_add(most.max(1))",
    );
    let mut status = vec![Complete; 17];
    for i in [5, 9, 11, 13] {
        status[i] = Error;
    }
    status[16] = Cancelled;
    assert_eq!(f.range.responses.len(), 17);
    let run = replay(
        f.range,
        &[(PAGES, &bad, &bad)],
        &f.support,
        // The unchanged edit is now refused before approval.
        &[
            (10, "edit_file", Deny),
            (12, "apply_patch", Deny),
            (14, "edit_file", Deny),
            (17, "apply_patch", Interrupt),
        ],
        "cancelled",
        &status,
    )
    .await;
    // The old recording retained the pointer after losing its covering read at request 8.
    for request in &run.requests {
        let results = told(request);
        for (at, (_, text)) in results.iter().enumerate() {
            if text.starts_with("No changes since last read of src/tools/pages.rs lines 84-103.") {
                assert!(results[..at].iter().any(|(_, page)| {
                    page.starts_with("(src/tools/pages.rs: lines 84-") && page.contains("fn until(")
                }));
            }
        }
    }
}

#[tokio::test]
async fn a_cut_cannot_keep_a_reference_to_the_cleared_read() {
    let f = fixtures().await;
    check_long_run(f).await;
}

// The second seed 901 run produced the same 22 calls and byte-identical
// file diff as 902. Use its own raw answers, excluding the cancelled tail.
#[tokio::test]
async fn seed_901_stops_after_three_failed_edits() {
    let mut f = fixtures().await;
    f.long.responses = decode(include_bytes!(
        "../../../../tests/fixtures/runtime_contract/ingress/long-901.json.gz"
    ))
    .await;
    check_long_run(f).await;
}

async fn check_long_run(f: Fixtures) {
    let [scan, pages, patch] = &f.long_after;
    assert!(patch.contains("let ended =") && patch.contains("let had_end ="));
    let files = [
        (SCAN, f.scan_source.as_str(), scan.as_str()),
        (PAGES, &f.pages_source, pages),
        (PATCH, &f.patch_source, patch),
    ];
    let mut status = vec![Complete; 22];
    for i in [16, 19, 21] {
        status[i] = Error;
    }
    assert_eq!(f.long.responses.len(), 22);
    let run = replay(
        f.long,
        &files,
        &f.support,
        &[3, 6, 9, 11, 13, 15, 17, 20, 22].map(|n| (n, "edit_file", Decision::Allow)),
        "cancelled",
        &status,
    )
    .await;
    let before = told(&run.requests[8]);
    let (id, note) = &before[7];
    assert!(note.starts_with("No changes since last read"));
    let after = told(&run.requests[9]);
    assert_eq!(run.admissions[9].cut, Some((19, 19)));
    assert_eq!(after[7].0, *id);
    assert_eq!(after[7].1, "[This result was removed to make room.]");
}

#[tokio::test]
async fn interrupted_901_shutdown_is_a_provider_error() {
    let f = fixtures().await;
    let run = replay(
        Trial {
            task: "hello".into(),
            responses: vec![f.shutdown],
        },
        &[],
        &f.support,
        &[],
        "failed",
        &[],
    )
    .await;
    assert_eq!(run.requests.len(), 1);
    // The flat shutdown is an SSE error in P03. No tool or approval may follow it.
    assert!(run.envelopes.iter().all(|e| !matches!(
        e.signal,
        RuntimeSignal::ToolCallStarted { .. } | RuntimeSignal::ApprovalRequest { .. }
    )));
}

#[tokio::test]
async fn last_line() {
    let f = fixtures().await;
    let bad = change(
        &f.pages_source,
        "first + ends - usize::from(text.ends_with('\\n'))",
        "first + ends",
    );
    let wrong = change(&bad, "        first + ends\n", "        first + ends + 1\n");
    assert_ne!(wrong, f.pages_source);
    let mut status = vec![Complete; 22];
    for i in [6, 10, 12, 14, 16, 19, 21] {
        status[i] = Error;
    }
    assert_eq!(f.last_line.responses.len(), 22);
    let decisions = [8, 15, 17, 20, 22].map(|n| (n, "edit_file", Decision::Allow));
    // Replay the complete answers only and interrupt after the last refusal.
    let run = replay(
        f.last_line,
        &[(PAGES, &bad, &wrong)],
        &f.support,
        &decisions,
        "cancelled",
        &status,
    )
    .await;
    // Both patches still expect the line replaced by the approved edit at request 8.
    for id in [
        "recorded-repair/1/tx_11_0001",
        "recorded-repair/1/tx_13_0001",
    ] {
        assert!(
            run.envelopes.iter().any(|e| matches!(&e.signal,
                RuntimeSignal::ToolCallFailed { tool_call_id, output, .. }
                if format!("{}/{}/{tool_call_id}", e.task_id, e.pulse) == id
                    && output.contains("does not fit src/tools/pages.rs")
            )),
            "{id}"
        );
    }
}

// A read after a requested change must not suppress the approval or write early.
#[tokio::test]
async fn interrupt_edit_before_readback() {
    let f = fixtures().await;
    let call = |id: &str, name: &str, input: Value| {
        [
            json!({"type":"message_start","message":{"id":id,"model":"local/default","role":"assistant","content":[]}}),
            json!({"type":"content_block_start","index":0,"content_block":{
                "type":"tool_use","id":id,"name":name,"input":input}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
            json!({"type":"message_stop"}),
        ].iter().map(|v| format!("data: {v}\n\n")).collect()
    };
    let text = "build:\n\tcc -O1 main.c\n";
    replay(
        Trial {
            task:
                "In the Makefile change the option -O1 to -O2. Then read the changed lines again."
                    .into(),
            responses: vec![
                call("r", "read_file", json!({"path":"Makefile"})),
                call(
                    "e",
                    "edit_file",
                    json!({"path":"Makefile","old_str":"-O1","new_str":"-O2"}),
                ),
            ],
        },
        &[("Makefile", text, text)],
        &f.support,
        &[(2, "edit_file", Decision::Interrupt)],
        "cancelled",
        &[Complete, Cancelled],
    )
    .await;
}
