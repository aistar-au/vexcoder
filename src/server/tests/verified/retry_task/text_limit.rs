use super::*;

fn truncated(protocol: ModelProtocol) -> String {
    done(protocol)
        .replace("\"stop\"", "\"length\"")
        .replace("end_turn", "max_tokens")
        .replace(r#""DONE""#, r#""The function has a""#)
}

#[tokio::test]
async fn text_limit_allows_one_more_request_to_make_the_edit() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let input = declared_rename(root);
        let replies = vec![
            tool_reply(protocol, "read", "read_file", json!({"path":"a.rs"})),
            truncated(protocol),
            tool_reply(
                protocol,
                "edit",
                "edit_file",
                json!({"path":"a.rs","old_str":"let a=0;use_it(a);","new_str":"let b=0;use_it(b);"}),
            ),
        ];
        let (requests, signals) = run(root, protocol, input, replies).await;
        assert_eq!(requests.len(), 3);
        assert!(user_text(&requests[2]).ends_with("The reply was cut at the output limit. No edit was made. Make the edit now with edit_file or apply_patch. Omit the explanation."));
        assert_eq!(signals.last().unwrap()["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(b);}\n"
        );
    }
}

#[tokio::test]
async fn text_limit_retry_belongs_to_the_task_across_attempts() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let input = declared_rename(root);
        let (requests, signals) = run(
            root,
            protocol,
            input,
            vec![truncated(protocol), done(protocol), truncated(protocol)],
        )
        .await;
        assert_eq!(requests.len(), 3);
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(
            signals.iter().any(|s| s["code"] == "runtime_error"
                && s["message"]
                    .as_str()
                    .is_some_and(|m| m == "stream error (incomplete_response): The reply was cut at the output limit twice. The task is incomplete.")),
            "{signals:?}"
        );
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn question_stops_at_the_text_limit() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let (requests, signals) = run(
            space.path(),
            protocol,
            "What changed?".into(),
            vec![truncated(protocol)],
        )
        .await;
        assert_eq!(requests.len(), 1);
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(
            signals.iter().any(|s| s["code"] == "incomplete_response"),
            "{signals:?}"
        );
    }
}

#[tokio::test]
async fn turn_recovery_is_available_again_in_the_next_attempt() {
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        let cut = cut::cut_edit(api)
            .replace("apply_patch", "read_file")
            .replace("edit_file", "read_file");
        let replies = vec![cut.clone(), done(api), cut.clone(), cut];
        let (requests, signals) = run(root, api, task, replies).await;
        assert_eq!(requests.len(), 4, "{signals:?}");
        for i in [1, 3] {
            assert!(user_text(&requests[i]).ends_with(
                "The output limit cut the tool call before it ran. Send a complete, smaller call."
            ));
        }
        assert!(signals.iter().any(|e| e["message"].as_str().is_some_and(|m|m.contains("stream error (cut_tool_call): The output limit interrupted another call. No call ran."))),"{signals:?}");
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(
            signals.iter().all(|e| e["type"] != "tool_call_started"
                && !e.to_string().contains("Validation passed."))
        );
        assert!(!root.join("checks").exists());
    }
}

// Colab last_line-find Chat 902 had a normal tool exchange between cuts.
// A cutoff has no edit ID because it reaches the client as text.
#[tokio::test]
async fn intervening_read_preserves_the_used_task_retry() {
    for api in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let task = declared_rename(root);
        let replies = vec![
            truncated(api),
            tool_reply(api, "read", "read_file", json!({"path":"a.rs"})),
            truncated(api),
        ];
        let (requests, signals) = run(root, api, task, replies).await;
        assert_eq!(requests.len(), 3);
        assert!(signals.iter().any(|e|e["message"]=="stream error (incomplete_response): The reply was cut at the output limit twice. The task is incomplete."));
        assert!(
            signals
                .iter()
                .all(|e| e["status"] != "completed" || e["type"] == "tool_call_completed")
        );
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(!root.join("checks").exists());
    }
}
