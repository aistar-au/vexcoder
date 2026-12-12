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
