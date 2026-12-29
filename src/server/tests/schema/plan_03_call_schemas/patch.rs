use super::*;
use fixture::Action;

const SOURCE: &str = "fn keep() {}\n";

async fn check(task: &str, input: Value, action: Action<'_>, after: &str) {
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let raw = reply(api, false, "", Some(&input.to_string()), false)
            .replace("read_file", "apply_patch");
        let data =
            fixture::capture_change(api, false, raw, SOURCE, after, action, Some(task)).await;
        let decision = match action {
            Action::Refuse(_) => None,
            Action::Deny => Some(false),
            Action::Approve | Action::ReplaceAndApprove(_) => Some(true),
        };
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
        let result = if matches!(action, Action::Approve) {
            "tool_call_completed"
        } else {
            "tool_call_failed"
        };
        let ends = data.signals(result);
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["tool_call_id"], calls[0]["tool_call_id"]);
        let reason = match action {
            Action::Refuse(reason) => reason,
            Action::ReplaceAndApprove(_) => "does not fit a.rs",
            _ => continue,
        };
        let output = ends[0]["output"].as_str().unwrap();
        assert!(output.contains(reason), "{api:?} {output}");
    }
}

#[tokio::test]
async fn unchanged_patch_content_needs_no_approval() {
    // Scripted edit unchanged-content/1/tx_1_0001 at a.rs.
    check(
        "unchanged-content",
        json!({"path":"a.rs","content":SOURCE}),
        Action::Refuse("already matches a.rs"),
        SOURCE,
    )
    .await;
}

#[tokio::test]
async fn context_only_patch_needs_no_approval() {
    check(
        "context-only",
        json!({"path":"a.rs","patch":"@@ -1 +1 @@\n fn keep() {}\n"}),
        Action::Refuse("changes nothing"),
        SOURCE,
    )
    .await;
}

#[tokio::test]
async fn valid_patch_respects_denial_and_final_newline() {
    let without_newline = SOURCE.trim_end_matches('\n');
    let input = json!({"path":"a.rs","content":without_newline});
    check("denied-change", input.clone(), Action::Deny, SOURCE).await;
    check("final-newline", input, Action::Approve, without_newline).await;
    check(
        "changed-hunk",
        json!({"path":"a.rs","patch":"@@ -1 +1 @@\n-fn keep() {}\n+fn changed() {}\n"}),
        Action::Approve,
        "fn changed() {}\n",
    )
    .await;
}

#[tokio::test]
async fn mismatched_hunk_needs_no_approval() {
    // Scripted edit missing-hunk/1/tx_1_0001 at a.rs.
    check(
        "missing-hunk",
        json!({"path":"a.rs","patch":"@@ -1 +1 @@\n-fn absent() {}\n+fn changed() {}\n"}),
        Action::Refuse("does not fit a.rs"),
        SOURCE,
    )
    .await;
}

#[tokio::test]
async fn approved_hunk_is_checked_again_after_a_concurrent_change() {
    // Scripted edit changed-during-review/1/tx_1_0001 at a.rs.
    let replacement = "fn elsewhere() {}\n";
    check(
        "changed-during-review",
        json!({"path":"a.rs","patch":"@@ -1 +1 @@\n-fn keep() {}\n+fn changed() {}\n"}),
        Action::ReplaceAndApprove(replacement),
        replacement,
    )
    .await;
}

#[tokio::test]
async fn empty_patch_content_needs_no_approval() {
    // Scripted edit empty-content/1/tx_1_0001 at a.rs.
    check(
        "empty-content",
        json!({"path":"a.rs","content":""}),
        Action::Refuse("apply_patch requires non-empty content"),
        SOURCE,
    )
    .await;
    check(
        "newline-only",
        json!({"path":"a.rs","content":"\n"}),
        Action::Approve,
        "\n",
    )
    .await;
}
