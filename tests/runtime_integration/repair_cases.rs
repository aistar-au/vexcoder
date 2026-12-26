use super::*;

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

// The fresh frozen 901 run produced the same 22 calls and byte-identical
// file diff as 902. Use its own raw answers, excluding the cancelled tail.
#[tokio::test]
async fn seed_901_stops_after_three_failed_edits() {
    let mut f = fixtures().await;
    f.long.responses = decode(include_bytes!(
        "../fixtures/runtime_contract/ingress/long-901.json.gz"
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
    assert_eq!(after[7].0, *id);
    assert_eq!(after[7].1, "[This result was removed to make room.]");
}

#[tokio::test]
async fn interrupted_901_shutdown_is_a_provider_error() {
    let response = fixtures().await.shutdown;
    let run = api::local_api(
        Protocol::MessagesV1,
        &script(vec![Step::Recorded(response)]),
    )
    .await;
    assert_eq!(run.requests.len(), 1);
    repair_receipt::check_pulse(&run, "failed", 0);
    let errors: Vec<_> = run
        .envelopes
        .iter()
        .filter_map(|e| match &e.signal {
            RuntimeSignal::Error {
                code, recoverable, ..
            } => Some((code.as_str(), *recoverable)),
            _ => None,
        })
        .collect();
    // The recorded flat error is not a typed error envelope. The runtime rejects it.
    assert_eq!(errors, [("unknown_provider_event", false)]);
    assert!(ends(&run).is_empty());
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
    let decisions = [8, 11, 13, 15, 17, 20, 22].map(|n| {
        (
            n,
            if matches!(n, 11 | 13) {
                "apply_patch"
            } else {
                "edit_file"
            },
            Decision::Allow,
        )
    });
    // Replay the complete answers only and interrupt after the last refusal.
    replay(
        f.last_line,
        &[(PAGES, &bad, &wrong)],
        &f.support,
        &decisions,
        "cancelled",
        &status,
    )
    .await;
}
