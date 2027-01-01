use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient, stream::text_normaliser::ArgumentSource};
use serde_json::json;

fn call(id: &str, tool: &str, content: &str) -> CheckedCall {
    CheckedCall::new(
        id,
        tool,
        json!({"path":"a","content":content}),
        ArgumentSource::Json,
        ToolPolicy::Full,
        &[],
    )
    .unwrap()
}

#[test]
fn plan_11_approval_redeems_only_the_reviewed_call() {
    let root = tempfile::tempdir().unwrap();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(Vec::new())));
    let mut task = ConversationManager::new(client, ToolOperator::new(root.path().into()));
    task.bind_task("a", None);
    task.begin_turn_doc("write".into(), PulseToolPolicy::Default);
    let original = call("one", "write_file", "approved");
    let grant = || Grant::new(&task, &original);
    assert!(grant().redeem(&task, &original));
    assert!(!grant().redeem(&task, &call("two", "write_file", "approved")));
    assert!(!grant().redeem(&task, &call("one", "apply_patch", "approved")));
    assert!(!grant().redeem(&task, &call("one", "write_file", "different")));
    let changed = grant();
    let pulse = task
        .task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap();
    pulse.tool_policy = PulseToolPolicy::TestsOnlyMutations;
    assert!(!changed.redeem(&task, &original));
    let next = Grant::new(&task, &original);
    task.task_doc
        .as_mut()
        .unwrap()
        .active_pulse
        .as_mut()
        .unwrap()
        .turn_index += 1;
    assert!(!next.redeem(&task, &original));
    let other = Grant::new(&task, &original);
    task.bind_task("b", None);
    assert!(!other.redeem(&task, &original));
    let replaced = Grant::new(&task, &original);
    task.client = Arc::new(ApiClient::new_mock(Arc::new(
        MockApiClient::new(Vec::new()),
    )));
    assert!(!replaced.redeem(&task, &original));
    let cancelled = Grant::new(&task, &original);
    task.cancel.cancel();
    assert!(!cancelled.redeem(&task, &original));
    assert!(!root.path().join("a").exists());
}

#[tokio::test]
async fn plan_11_approval_changed_argument_stops_before_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(Vec::new())));
    let mut task = ConversationManager::new(client, ToolOperator::new(root.path().into()));
    task.bind_task("a", None);
    task.begin_turn_doc("write".into(), PulseToolPolicy::Default);
    let original = call("one", "write_file", "approved");
    let changed = call("one", "write_file", "different");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let approve = async {
        let Some(ConversationStreamUpdate::ToolApprovalRequest(request)) = rx.recv().await else {
            panic!("expected one decision")
        };
        request.response_tx.send(true).unwrap();
    };
    let (decision, ()) = tokio::join!(
        task.request_tool_approval(&original, &[], None, None, Some(&tx)),
        approve
    );
    let grant = decision.expect("approved");
    let result = task
        .execute_proposal(
            &mut Produced::default(),
            (&changed, Some(grant)),
            Duration::from_secs(2),
            None,
            None,
            Default::default(),
        )
        .await;
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("changed after approval")
    );
    assert!(!root.path().join("a").exists());
}

mod git_calls {
    use super::*;
    use crate::git::started;
    use crate::test_support::git::{init_repo, run};
    use std::path::Path;

    fn task(root: &Path) -> ConversationManager {
        init_repo(root);
        let client = ApiClient::new_mock(Arc::new(MockApiClient::new(Vec::new())));
        let mut task = ConversationManager::new(client, ToolOperator::new(root.into()));
        task.bind_task("a", None);
        task.begin_turn_doc("commit".into(), PulseToolPolicy::Default);
        task
    }

    fn git(tool: &str, input: serde_json::Value) -> CheckedCall {
        let source = ArgumentSource::Json;
        CheckedCall::new("one", tool, input, source, ToolPolicy::Full, &[]).unwrap()
    }

    /// Asks and answers yes. Returns the grant and the text of the prompt.
    async fn approved<'a>(
        task: &ConversationManager,
        call: &'a CheckedCall,
    ) -> (Grant<'a>, String) {
        let review = task.review_git(call).await.unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let answer = async {
            let Some(ConversationStreamUpdate::ToolApprovalRequest(request)) = rx.recv().await
            else {
                panic!("expected one decision")
            };
            request.response_tx.send(true).unwrap();
            request.input_preview
        };
        let ask = task.request_tool_approval(call, &[], None, review, Some(&tx));
        let (grant, prompt) = tokio::join!(ask, answer);
        (grant.expect("approved"), prompt)
    }

    async fn execute(
        task: &ConversationManager,
        call: &CheckedCall,
        grant: Option<Grant<'_>>,
    ) -> Result<String> {
        let (call, limit) = ((call, grant), Duration::from_secs(20));
        task.execute_proposal(
            &mut Produced::default(),
            call,
            limit,
            None,
            None,
            Default::default(),
        )
        .await
    }

    fn staged(root: &Path) -> String {
        crate::git::text(root, &["diff", "--cached", "--name-only"]).unwrap()
    }

    fn head(root: &Path) -> String {
        crate::git::text(root, &["rev-parse", "HEAD"]).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_folder_is_staged_as_it_was_reviewed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let task = task(root);
        std::fs::create_dir(root.join("notes")).unwrap();
        std::fs::write(root.join("notes/seen.txt"), "seen").unwrap();
        let call = git("git_add", json!({"path":"notes"}));
        let (grant, prompt) = approved(&task, &call).await;
        assert!(
            prompt.contains("(1)") && prompt.contains("notes/seen.txt"),
            "{prompt}"
        );
        std::fs::write(root.join("notes/later.txt"), "later").unwrap();
        execute(&task, &call, Some(grant)).await.unwrap();
        assert_eq!(staged(root), "notes/seen.txt");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_commit_is_the_reviewed_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let task = task(root);
        std::fs::write(root.join("tracked.txt"), "changed\n").unwrap();
        run(root, &["add", "tracked.txt"]);
        let call = git("git_commit", json!({"message":"a change"}));
        let (grant, prompt) = approved(&task, &call).await;
        assert!(
            prompt.contains("tracked.txt") && prompt.contains("a change"),
            "{prompt}"
        );
        execute(&task, &call, Some(grant)).await.unwrap();
        let tree = crate::git::text(root, &["rev-parse", "HEAD^{tree}"]).unwrap();
        assert!(prompt.contains(&tree), "{tree}: {prompt}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_commit_stops_before_git_when_the_reviewed_state_moved() {
        for moved in [
            &["add", "late.txt"][..],
            &["commit", "--allow-empty", "--only", "-m", "another"],
            &["checkout", "-q", "-b", "another"],
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let task = task(root);
            for name in ["tracked.txt", "late.txt"] {
                std::fs::write(root.join(name), "changed\n").unwrap();
            }
            run(root, &["add", "tracked.txt"]);
            let call = git("git_commit", json!({"message":"a change"}));
            let (grant, _) = approved(&task, &call).await;
            run(root, moved);
            let (before, count) = (head(root), started(root));
            let error = execute(&task, &call, Some(grant)).await.unwrap_err();
            assert!(
                error.to_string().contains("changed after approval"),
                "{error}"
            );
            assert_eq!(started(root), count, "{moved:?}");
            assert_eq!(head(root), before);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_stale_or_missing_decision_starts_no_git_process() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut task = task(root);
        std::fs::write(root.join("tracked.txt"), "changed\n").unwrap();
        let add = git("git_add", json!({"path":"tracked.txt"}));
        let other = git("git_add", json!({"path":".gitignore"}));
        let commit = git("git_commit", json!({"message":"a change"}));
        let count = started(root);
        for call in [&add, &commit] {
            let error = execute(&task, call, None).await.unwrap_err();
            assert!(error.to_string().contains("no approval"), "{error}");
        }
        assert_eq!(started(root), count);
        for call in [&add, &commit] {
            // The approval of one call serves neither another path nor the other tool.
            for wrong in [&add, &other, &commit] {
                if std::ptr::eq(wrong, call) {
                    continue;
                }
                let (grant, _) = approved(&task, call).await;
                let count = started(root);
                assert!(execute(&task, wrong, Some(grant)).await.is_err());
                assert_eq!(started(root), count);
            }
        }
        for call in [&add, &commit] {
            let (grant, _) = approved(&task, call).await;
            let doc = task.task_doc.as_mut().unwrap();
            doc.active_pulse.as_mut().unwrap().turn_index += 1;
            let count = started(root);
            assert!(execute(&task, call, Some(grant)).await.is_err());
            assert_eq!(started(root), count);
        }
        assert_eq!(staged(root), "");
    }
}
