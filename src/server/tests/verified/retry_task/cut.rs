use super::*;

const CUT_NOTICE: &str = "The last edit was cut off and nothing changed. Send a shorter edit with only the lines that change.";

pub(super) fn cut_edit(protocol: ModelProtocol) -> String {
    cut_with(protocol, r#"{"path":"a.rs","old_str":"fn f()"#)
}

pub(super) fn cut_with(protocol: ModelProtocol, partial: &str) -> String {
    // The output limit leaves both calls in this reply unused.
    let first = json!({"path":"a.rs","content":"fn wrong() {}\n"});
    let frames = if protocol == ModelProtocol::ChatCompat {
        let calls = [
            json!({"index":0,"type":"function","id":"unused","function":{"name":"apply_patch","arguments":first.to_string()}}),
            json!({"index":1,"type":"function","id":"partial","function":{"name":"edit_file","arguments":partial}}),
        ];
        vec![
            json!({"choices":[{"index":0,"delta":{"tool_calls":calls},"finish_reason":null}]}),
            json!({"choices":[{"index":0,"delta":{},"finish_reason":"length"}]}),
        ]
    } else {
        vec![
            json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"m","content":[]}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"unused","name":"apply_patch","input":first}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"partial","name":"edit_file","input":{}}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":partial}}),
            json!({"type":"content_block_stop","index":1}),
            json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":512}}),
            json!({"type":"message_stop"}),
        ]
    };
    let mut reply: String = frames
        .into_iter()
        .map(|f| format!("data: {f}\n\n"))
        .collect();
    if protocol == ModelProtocol::ChatCompat {
        reply.push_str("data: [DONE]\n\n");
    }
    reply
}

#[tokio::test]
async fn cut_off_edit_retries_with_a_short_edit() {
    for protocol in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let input = declared_rename(root);
        let replies = vec![
            cut_edit(protocol),
            tool_reply(protocol, "read", "read_file", json!({"path":"a.rs"})),
            tool_reply(
                protocol,
                "short",
                "edit_file",
                json!({"path":"a.rs","old_str":"let a=0;use_it(a);","new_str":"let b=0;use_it(b);"}),
            ),
        ];
        let (requests, signals) = run(root, protocol, input, replies).await;
        assert!(
            user_text(&requests[1]).ends_with(&format!("{CUT_NOTICE}\nRename `a` to `b` in these lines, one line per edit:\n1: fn f(){{let a=0;use_it(a);}}")),
            "{protocol:?} {}",
            user_text(&requests[1])
        );
        assert!(!requests[1].to_string().contains("wrong"));
        assert_eq!(
            signals
                .iter()
                .filter(|s| s["type"] == "tool_call_started")
                .count(),
            2
        );
        assert_eq!(signals.last().unwrap()["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(b);}\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            "checked\n"
        );
    }
}

#[tokio::test]
async fn three_cut_off_edits_stop_with_the_reason() {
    for protocol in [ModelProtocol::MessagesV1, ModelProtocol::ChatCompat] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let input = declared_rename(root);
        let (requests, signals) = run(root, protocol, input, vec![cut_edit(protocol); 3]).await;
        for (n, request) in requests.iter().enumerate() {
            assert_eq!(user_text(request).matches(CUT_NOTICE).count(), n);
        }
        assert!(
            signals
                .iter()
                .all(|s| s["type"] != "tool_call_started" && s["type"] != "approval_request")
        );
        assert_eq!(signals.last().unwrap()["status"], "failed");
        let error = &signals[signals.len() - 2];
        assert_eq!(error["code"], "verification_failed");
        assert_eq!(
            error["message"],
            format!("Check failed 3 times. {CUT_NOTICE}")
        );
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let a=0;use_it(a);}\n"
        );
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn cut_off_edits_share_the_six_attempt_limit() {
    for protocol in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let input = declared_rename(root);
        // Two stops without edits, two incomplete renames and two cut replies.
        let replies = vec![
            done(protocol),
            cut_edit(protocol),
            done(protocol),
            tool_reply(protocol, "read", "read_file", json!({"path":"a.rs"})),
            tool_reply(
                protocol,
                "partial_rename",
                "edit_file",
                json!({"path":"a.rs","old_str":"let a=0;","new_str":"let b=0;"}),
            ),
            done(protocol),
            done(protocol),
            cut_edit(protocol),
        ];
        let (_, signals) = run(root, protocol, input, replies).await;
        let expected = format!("Edit attempt limit reached (6). {CUT_NOTICE}");
        assert!(
            signals.iter().any(|s| s["line"] == expected),
            "{protocol:?} {:?}",
            signals.iter().rev().take(4).collect::<Vec<_>>()
        );
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(a);}\n"
        );
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn ordinary_turn_keeps_one_correction_for_a_cut_off_edit() {
    for protocol in [ModelProtocol::ChatCompat, ModelProtocol::MessagesV1] {
        let space = tempfile::tempdir().unwrap();
        let root = space.path();
        let (requests, signals) = run(
            root,
            protocol,
            "Rename a to b in a.rs.".into(),
            vec![cut_edit(protocol); 2],
        )
        .await;
        assert!(user_text(&requests[1]).ends_with(
            "The output limit cut the tool call before it ran. Send a complete, smaller call."
        ));
        assert!(
            signals
                .iter()
                .all(|s| s["type"] != "tool_call_started" && s["type"] != "approval_request")
        );
        assert_eq!(signals.last().unwrap()["status"], "failed");
        assert!(
            signals.iter().any(|s| s["message"].as_str().is_some_and(
                |m| m.contains("The output limit interrupted another call. No call ran.")
            )),
            "{signals:?}"
        );
        assert!(!root.join("a.rs").exists());
    }
}

// The two captured calls stopped before dispatch. Neither has a local edit ID.
// Messages 918, round 24, provider m5K5rIIVuSJCUsFXTdItS8Qd2d4EuPOL.
// Messages 902, round 15, provider l1ha5leB4GjEXWH87KNhlIMfbqaEmrrL.
#[tokio::test]
async fn repeated_start_runs_one_edit_after_two_recorded_output_limits() {
    let protocol = ModelProtocol::MessagesV1;
    let space = tempfile::tempdir().unwrap();
    let root = space.path();
    let input = declared_rename(root);
    let args = json!({"path":"a.rs","old_str":"let a=0;use_it(a);","new_str":"let b=0;use_it(b);"});
    let raw = args.to_string();
    let (prefix, last) = raw.split_at(raw.len() - 1);
    let header = json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"e","name":"edit_file"}});
    let part = |s: &str| json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":s}});
    let complete=[
        json!({"type":"message_start","message":{"id":"m","model":"m","role":"assistant","content":[]}}),
        header.clone(),part(prefix),header,part(last),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
        json!({"type":"message_stop"})
    ].into_iter().map(|e|format!("data: {e}\n\n")).collect();
    let replies = vec![
        include_str!("../../../../../tests/fixtures/runtime_contract/messages-repeated-edit.sse")
            .to_owned(),
        include_str!("../../../../../tests/fixtures/runtime_contract/messages-repeated-start.sse")
            .to_owned(),
        tool_reply(protocol, "read", "read_file", json!({"path":"a.rs"})),
        complete,
    ];
    let (requests, signals) = run(root, protocol, input, replies).await;
    assert_eq!(requests.len(), 4);
    for n in [1, 2] {
        assert!(user_text(&requests[n]).contains(CUT_NOTICE));
    }
    let calls: Vec<_> = signals
        .iter()
        .filter(|e| e["type"] == "tool_call_started")
        .collect();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["tool_name"], "read_file");
    assert_eq!(calls[1]["tool_name"], "edit_file");
    assert_eq!(calls[1]["arguments"], args);
    assert_eq!(signals.last().unwrap()["status"], "completed");
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        "fn f(){let b=0;use_it(b);}\n"
    );
}
