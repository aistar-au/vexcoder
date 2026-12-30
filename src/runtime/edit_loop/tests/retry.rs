use super::readback::{approved_copy, patch, scripted};
use super::*;

#[tokio::test]
async fn retry_preserves_prefix_and_authority() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("a.rs");
    let original = "fn old() {}\n";
    std::fs::write(&path, original).unwrap();
    let (mut ctx, script) = scripted(
        root,
        vec![patch("denied", "fn changed() {}\n"), vec![], vec![]],
        None,
        false,
    );
    let mut driver = EditLoop::new("denial".into())
        .with_working_dir(root.into())
        .with_max_turns(1);
    let outcome = driver
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    assert_eq!(
        (outcome, script.requests.lock().unwrap().len()),
        (EditLoopOutcome::ApprovalDenied, 1)
    );
    assert_eq!(
        ctx.test_task_status().await,
        crate::runtime::task_state::TaskStatus::Failed
    );

    let (mut ctx, script) = scripted(root, vec![vec![]; 6], None, true);
    let mut driver = EditLoop::new("repeat".into()).with_working_dir(root.into());
    let outcome = driver
        .run("Rename".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    let requests = script.requests.lock().unwrap();
    assert_eq!(requests.len(), 3, "{outcome:?}");
    assert!(
        matches!(outcome, EditLoopOutcome::RepeatedFailure{notice} if notice.contains("3 times"))
    );
    for pair in requests.windows(2) {
        assert_prefix(&pair[0], &pair[1]);
        let next = &pair[1];
        assert_eq!(
            next[pair[0].len()..]
                .iter()
                .filter(|m| m.role == "user")
                .count(),
            1
        );
        let crate::types::Content::Text(notice) = &next.last().unwrap().content else {
            panic!("missing retry")
        };
        assert_eq!(
            notice,
            "The workspace is unchanged. The task is incomplete."
        );
    }
}

fn assert_prefix(previous: &[crate::types::ApiMessage], next: &[crate::types::ApiMessage]) {
    use crate::api::client::chat_compat_messages;
    let before = chat_compat_messages(previous, "system");
    let after = chat_compat_messages(next, "system");
    assert_eq!(
        serde_json::to_vec(&before).unwrap(),
        serde_json::to_vec(&after[..before.len()]).unwrap()
    );
    assert_eq!(
        serde_json::to_vec(previous).unwrap(),
        serde_json::to_vec(&next[..previous.len()]).unwrap()
    );
}

#[tokio::test]
async fn native_retry_needs_a_delivered_read() {
    use super::readback::call;
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a.rs");
    registry(root.path());
    for reread in [false, true] {
        std::fs::write(&path, "fn f(){let a=0;use_it(a);}").unwrap();
        let partial = "fn f(){let b=0;use_it(a);}";
        let exact = "fn f(){let b=0;use_it(b);}";
        let mut responses = vec![patch("partial", partial), vec![]];
        if reread {
            responses.push(call(
                "read",
                "read_file",
                serde_json::json!({"path":"a.rs"}),
            ))
        }
        responses.extend([patch("complete", exact), vec![]]);
        let (mut ctx, script) = scripted(root.path(), responses, None, true);
        let mut driver = EditLoop::new("repair".into())
            .with_working_dir(root.path().into())
            .with_max_turns(2);
        let outcome = driver
            .run(
                policy("a.rs", "a", "b", "function='f'"),
                &mut ctx,
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        let requests = script.requests.lock().unwrap();
        assert_prefix(&requests[1], &requests[2]);
        let crate::types::Content::Text(cue) = &requests[2].last().unwrap().content else {
            panic!("retry notice")
        };
        assert_eq!(
            cue,
            "Rename `a` to `b` in these lines, one line per edit:\n1: fn f(){let b=0;use_it(a);}"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            if reread { exact } else { partial }
        );
        assert_eq!(
            matches!(outcome, EditLoopOutcome::FinishedUnverified),
            reread
        );
    }
}

#[tokio::test]
async fn distinct_revisions_reach_the_cap() {
    let guard = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&guard, "VEX_MAX_API_MESSAGES");
    guard.set_var("VEX_MAX_API_MESSAGES", "32");
    use super::readback::call;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    registry(root);
    std::fs::write(root.join("a.rs"), "fn f(){let a=0;use_it(a);}").unwrap();
    let mut responses = vec![];
    for n in 1..=3 {
        responses.push(call(
            &format!("read{n}"),
            "read_file",
            serde_json::json!({"path":"a.rs"}),
        ));
        responses.push(approved_copy(
            root,
            &format!("change{n}"),
            &format!("fn f(){{let b={n};use_it(a);}}"),
        ));
        responses.push(vec![]);
    }
    let (mut ctx, _) = scripted(root, responses, None, true);
    let mut driver = EditLoop::new("cap".into())
        .with_working_dir(root.into())
        .with_max_turns(3);
    let outcome = driver
        .run(
            policy("a.rs", "a", "b", "function='f'"),
            &mut ctx,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(
        matches!(outcome, EditLoopOutcome::MaxTurnsReached{last_error:Some(ref line), ..} if line.contains("a.rs:1"))
    );
    assert!(
        std::fs::read_to_string(root.join("a.rs"))
            .unwrap()
            .contains("b=3")
    );
}

#[test]
fn retry_notice_is_one_bounded_line() {
    let notice = crate::runtime::validation::bounded_notice(&format!("a\n{}", "é".repeat(320)));
    assert_eq!(notice.chars().count(), 300);
    assert!(notice.starts_with("a ") && notice.ends_with('…'));
}

#[cfg(unix)]
#[tokio::test]
async fn failed_post_hook_stops_after_the_landed_edit() {
    use crate::config::{HookConfig, HookOnFail, HookTrigger};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bytes = "fn patched() {}\n";
    let manager = ConversationManager::new_with_hooks(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![patch("landed", bytes)]))),
        crate::tools::ToolOperator::new(root.into()),
        vec![HookConfig {
            trigger: HookTrigger::PostTool,
            tool: "apply_patch".into(),
            command: "sh".into(),
            args: vec!["-c".into(), "exit 7".into()],
            on_fail: HookOnFail::Abort,
        }],
    );
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let listener = tokio::spawn(async move {
        let mut primary = false;
        let mut notice = false;
        while let Some(update) = rx.recv().await {
            match update {
                UiUpdate::ToolApprovalRequest(req) => {
                    let _ = req.response_tx.send(true);
                }
                UiUpdate::StreamBlockStart {
                    block:
                        crate::state::StreamBlock::ToolResult {
                            is_error, output, ..
                        },
                    ..
                } => primary = !is_error && output.contains("Applied patch"),
                UiUpdate::TranscriptLine(line) if line.contains("exit code 7") => notice = true,
                _ => {}
            }
        }
        (primary, notice)
    });
    let mut ctx = RuntimeContext::new(manager, tx, CancellationToken::new());
    let mut driver = EditLoop::new("hook".into()).with_working_dir(root.into());
    let error = driver
        .run("Apply".into(), &mut ctx, &CancellationToken::new())
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("exit code 7"), "{error:#}");
    assert_eq!(
        ctx.test_task_status().await,
        crate::runtime::task_state::TaskStatus::Failed
    );
    drop(ctx);
    assert_eq!(listener.await.unwrap(), (true, true));
    assert_eq!(std::fs::read_to_string(root.join("a.rs")).unwrap(), bytes);
}

#[tokio::test]
async fn cancelled_approval_never_retries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![patch(
        "cancel", "fn f(){}",
    )])));
    let manager = ConversationManager::new(client, crate::tools::ToolOperator::new(root.into()));
    let (tx, mut rx) = crate::runtime::inbox::channel();
    let cancel = CancellationToken::new();
    let mut ctx = RuntimeContext::new(manager, tx, cancel.clone());
    let mut driver = EditLoop::new("interrupt".into()).with_working_dir(root.into());
    let stop = async {
        while let Some(update) = rx.recv().await {
            if let UiUpdate::ToolApprovalRequest(_) = update {
                cancel.cancel();
                break;
            }
        }
    };
    let (result, ()) = tokio::join!(driver.run("Apply".into(), &mut ctx, &cancel), stop);
    assert_eq!(result.unwrap(), EditLoopOutcome::Cancelled);
    assert!(!root.join("a.rs").exists());
}
