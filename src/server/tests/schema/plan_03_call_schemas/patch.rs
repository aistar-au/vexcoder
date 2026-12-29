use super::*;

const SOURCE: &str = "fn keep() {}\n";

async fn check(task: &str, input: Value, decision: Option<bool>, after: &str) {
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let raw = reply(api, false, "", Some(&input.to_string()), false)
            .replace("read_file", "apply_patch");
        let data = fixture::capture_change(
            api,
            false,
            raw,
            SOURCE,
            after,
            decision == Some(true),
            Some(task),
        )
        .await;
        let calls = data.signals("tool_call_started");
        assert_eq!(calls.len(), 1);
        let first = &data.frames[0];
        assert_eq!(first["task_id"], task);
        assert_eq!(first["pulse"], 1);
        assert_eq!(calls[0]["tool_call_id"], "tx_1_0001");
        assert_eq!(calls[0]["tool_name"], "apply_patch");
        assert_eq!(
            data.signals("approval_request").len(),
            usize::from(decision.is_some()),
            "{api:?} {input}"
        );
        let resolutions = data.signals("approval_resolved");
        assert_eq!(resolutions.len(), usize::from(decision.is_some()));
        if let Some(allow) = decision {
            assert_eq!(resolutions[0]["approved"], allow);
        }
        let result = if decision == Some(true) {
            "tool_call_completed"
        } else {
            "tool_call_failed"
        };
        let ends = data.signals(result);
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["tool_call_id"], calls[0]["tool_call_id"]);
        if input["content"] == SOURCE {
            assert!(
                ends[0]["output"]
                    .as_str()
                    .unwrap()
                    .contains("already matches a.rs")
            );
        }
    }
}

#[tokio::test]
async fn unchanged_patch_content_needs_no_approval() {
    // Scripted edit unchanged-content/1/tx_1_0001 at a.rs.
    check(
        "unchanged-content",
        json!({"path":"a.rs","content":SOURCE}),
        None,
        SOURCE,
    )
    .await;
}

#[tokio::test]
async fn context_only_patch_needs_no_approval() {
    check(
        "context-only",
        json!({"path":"a.rs","patch":"@@ -1 +1 @@\n fn keep() {}\n"}),
        None,
        SOURCE,
    )
    .await;
}

#[tokio::test]
async fn valid_patch_respects_denial_and_final_newline() {
    let without_newline = SOURCE.trim_end_matches('\n');
    let input = json!({"path":"a.rs","content":without_newline});
    check("denied-change", input.clone(), Some(false), SOURCE).await;
    check("final-newline", input, Some(true), without_newline).await;
    check(
        "changed-hunk",
        json!({"path":"a.rs","patch":"@@ -1 +1 @@\n-fn keep() {}\n+fn changed() {}\n"}),
        Some(true),
        "fn changed() {}\n",
    )
    .await;
}
