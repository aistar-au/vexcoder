use super::*;
use crate::runtime::RuntimeSignal;

const STATUS: &str = "auth status --active --hostname github.com";
const IDENTITY: &str = "api --hostname github.com user --jq .login";
const REPOSITORY: &str = "api --hostname github.com repos/team/project --jq select(.permissions.pull == true) | .full_name";

#[rstest::rstest]
#[case::missing_git("git", Failure::Git, "Install Git and check PATH", &[])]
#[case::missing_gh("gh", Failure::Missing, "Install gh and run gh auth login or set GH_TOKEN", &[])]
#[case::absent_token("absent", Failure::Auth, "gh auth login or set GH_TOKEN", &[STATUS])]
#[case::expired_token("expired", Failure::Auth, "gh auth login or set GH_TOKEN", &[STATUS])]
#[case::wrong_host("host", Failure::Host, "Use github.com and check GH_HOST", &[])]
#[case::wrong_account("account", Failure::Account, "Check the approved account and active gh identity", &[STATUS, IDENTITY])]
#[case::wrong_repository("mismatch", Failure::Repository, "Check the approved repository and read permission", &[STATUS, IDENTITY, REPOSITORY])]
#[case::insufficient_scope("denied", Failure::Repository, "Check the approved repository and read permission", &[STATUS, IDENTITY, REPOSITORY])]
#[tokio::test]
async fn preflight_rejects_without_mutation(
    #[case] scenario: &str,
    #[case] expected: Failure,
    #[case] remedy: &str,
    #[case] permitted: &[&str],
) {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (mut tools, mut request) = fixture(cwd);
    match scenario {
        "git" => tools.git = None,
        "gh" => tools.gh = None,
        "host" => tools.host = Some("other.invalid".into()),
        "account" => request.account = "other".into(),
        "absent" | "expired" | "denied" | "mismatch" => fs::write(cwd.join(scenario), "").unwrap(),
        _ => unreachable!(),
    }
    let error = approved(&tools, cwd, &request).await.unwrap_err();
    assert_eq!(error, expected);
    let RuntimeSignal::ToolCallFailed {
        tool_call_id,
        output,
        ..
    } = error.signal("preflight".into())
    else {
        panic!("expected a typed failure");
    };
    assert_eq!(tool_call_id, "preflight");
    assert_eq!(output, expected.to_string());
    assert!(output.contains(remedy));
    assert!(!cwd.join("unexpected").exists());
    let calls = cwd.join("calls");
    if permitted.is_empty() {
        assert!(!calls.exists());
    } else {
        let actual = fs::read_to_string(calls).unwrap();
        assert_eq!(actual.lines().collect::<Vec<_>>(), permitted);
    }
}

#[tokio::test]
async fn operator_preflight_requires_a_live_approval_receiver() {
    use crate::state::ConversationStreamUpdate;
    use crate::tools::ToolOperator;
    let dir = tempfile::tempdir().unwrap();
    let operator = ToolOperator::new(dir.path().into());
    let policy = FileApprovalPolicy::default();
    let (_, request) = fixture(dir.path());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    let delivery = async {
        let Some(ConversationStreamUpdate::ToolApprovalRequest(prompt)) = rx.recv().await else {
            panic!("expected repository approval request");
        };
        prompt.response_tx.send(false).unwrap();
    };
    let (result, ()) = tokio::join!(
        operator.verify_repository(&request, &policy, &tx, std::future::pending()),
        delivery
    );
    assert_eq!(result, Err(Failure::Denied));
    assert_eq!(
        operator
            .verify_repository(&request, &policy, &tx, std::future::ready(()))
            .await,
        Err(Failure::Cancelled)
    );
    assert!(rx.try_recv().is_err());
    drop(rx);
    assert_eq!(
        operator
            .verify_repository(&request, &policy, &tx, std::future::pending())
            .await,
        Err(Failure::Denied)
    );
}

/// Exercise production discovery in a child so concurrent tests keep their PATH.
#[tokio::test]
async fn approved_repository_read_uses_the_delivered_scope_once() {
    const CHILD: &str = "VEX_TEST_APPROVED_REPOSITORY_READ";
    let Some(directory) = std::env::var_os(CHILD) else {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().canonicalize().unwrap();
        let _ = fixture(&cwd);
        executable(&cwd, "git", "exit 1");
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("PATH", &cwd)
            .env(CHILD, &cwd)
            .current_dir(&cwd)
            .args(["--exact", "git::admission::tests::diagnostics::approved_repository_read_uses_the_delivered_scope_once"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let calls = fs::read_to_string(cwd.join("calls")).unwrap();
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [STATUS, IDENTITY, REPOSITORY]
        );
        assert!(!cwd.join("unexpected").exists());
        return;
    };
    use crate::state::ConversationStreamUpdate;
    let cwd = PathBuf::from(directory);
    assert_eq!(cwd, std::env::current_dir().unwrap());
    assert_eq!(Tools::local().gh, Some(cwd.join("gh")));
    let operator = crate::tools::ToolOperator::new(cwd.clone());
    let request = Scope {
        task: "work".into(),
        host: HOST.into(),
        account: "operator".into(),
        repository: "team/project".into(),
        operation: Operation::RepositoryRead,
    };
    let policy = FileApprovalPolicy::default();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    for approved in [true, false] {
        let delivery = async {
            let Some(ConversationStreamUpdate::ToolApprovalRequest(prompt)) =
                timeout(LIMIT, rx.recv()).await.unwrap()
            else {
                panic!("expected a fresh repository decision");
            };
            assert_eq!(
                serde_json::from_str::<Scope>(&prompt.input_preview).unwrap(),
                request
            );
            assert_eq!(cwd.join("calls").exists(), !approved);
            prompt.response_tx.send(approved).unwrap();
        };
        let (result, ()) = tokio::join!(
            operator.verify_repository(&request, &policy, &tx, std::future::pending()),
            delivery
        );
        assert_eq!(
            result,
            if approved {
                Ok(())
            } else {
                Err(Failure::Denied)
            }
        );
    }
}
