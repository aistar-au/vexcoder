use super::*;
use crate::{
    config::McpTransport,
    runtime::{ApprovalPolicy, FileApprovalPolicy},
};
use std::{fs, os::unix::fs::PermissionsExt};

fn executable(dir: &Path, name: &str, script: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path.canonicalize().unwrap()
}

fn fixture(dir: &Path) -> (Tools, Scope) {
    let gh = executable(
        dir,
        "gh",
        r#"
if test "$1" = --version; then echo "gh version 2.60.0"; exit 0; fi
test "$GH_PROMPT_DISABLED" = 1
test "$GH_HOST" = github.com
if read -r line; then exit 2; fi
echo "$*" >> calls
case "$*" in
 "auth status --active --hostname github.com") test ! -f absent || exit 4
 echo "configured account operator"
 test ! -f expired || { echo ghp_fixtureonly >&2; exit 1; } ;;
 "auth token --hostname github.com") cat credential ;;
 "api --hostname github.com user --jq .login")
 case "${GH_TOKEN-}:${GITHUB_TOKEN-}" in
   synthetic-primary:) echo envaccount ;;
   :synthetic-secondary) echo secondaccount ;;
   *) echo operator ;;
 esac ;;
 "api --hostname github.com repos/team/project --jq "*)
 test ! -f denied || exit 1
 test ! -f mismatch || { echo team/other; exit 0; }
 echo team/project ;;
 *) touch unexpected; exit 1 ;;
esac"#,
    );
    let scope = Scope {
        host: HOST.into(),
        account: "operator".into(),
        repository: "team/project".into(),
        task: "work".into(),
        operation: Operation::RepositoryRead,
    };
    (
        Tools {
            git: Some(gh.clone()),
            gh: Some(gh),
            host: None,
            environment: None,
        },
        scope,
    )
}

fn granted(scope: &Scope) -> (Scope, tokio::sync::oneshot::Receiver<bool>) {
    let (request, approval) =
        crate::state::ToolApprovalRequest::repository_preflight(scope).unwrap();
    request.response_tx.send(true).unwrap();
    (scope.clone(), approval)
}

async fn approved(tools: &Tools, cwd: &Path, scope: &Scope) -> Result<()> {
    tools
        .check(
            cwd,
            scope,
            Some(granted(scope)),
            &FileApprovalPolicy::default(),
        )
        .await
}

#[tokio::test]
async fn check_identity_expiry_and_scope_without_mutation() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (mut tools, mut request) = fixture(cwd);
    assert_eq!(
        version(tools.gh.as_deref(), cwd, "gh version ", Failure::Missing)
            .await
            .unwrap(),
        "2.60.0"
    );
    approved(&tools, cwd, &request).await.unwrap();
    request.account = "different".into();
    assert_eq!(approved(&tools, cwd, &request).await, Err(Failure::Account));
    request.account = "operator".into();
    fs::write(cwd.join("denied"), "").unwrap();
    assert_eq!(
        approved(&tools, cwd, &request).await,
        Err(Failure::Repository)
    );
    fs::write(cwd.join("expired"), "").unwrap();
    let err = approved(&tools, cwd, &request).await.unwrap_err();
    assert_eq!(err, Failure::Auth);
    assert!(err.to_string().contains("gh auth login"));
    assert!(
        !serde_json::to_string(&err.signal("call_1".into()))
            .unwrap()
            .contains("fixtureonly")
    );
    tools.gh = None;
    assert_eq!(approved(&tools, cwd, &request).await, Err(Failure::Missing));
    assert!(Failure::Missing.to_string().contains("Install gh"));
    assert!(!cwd.join("unexpected").exists());
}

#[tokio::test]
async fn rejection_precedes_any_probe() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (tools, scope) = fixture(cwd);
    let policy = FileApprovalPolicy::default();
    assert_eq!(
        verify(cwd, &scope, None, &policy, std::future::ready(())).await,
        Err(Failure::Cancelled)
    );
    assert_eq!(
        tools.check(cwd, &scope, None, &policy).await,
        Err(Failure::Denied)
    );
    let path = cwd.join("policy.toml");
    fs::write(&path, "[capabilities]\nnetwork='deny'").unwrap();
    let denied = FileApprovalPolicy::load_from_file(&path).unwrap();
    assert_eq!(
        tools
            .check(cwd, &scope, Some(granted(&scope)), &denied)
            .await,
        Err(Failure::Denied)
    );
    for change in [0, 1, 2, 3, 4] {
        let mut other = scope.clone();
        match change {
            0 => other.host = "other.invalid".into(),
            1 => other.task = "other".into(),
            2 => other.repository = "other/repo".into(),
            3 => other.account = "other".into(),
            _ => {
                other.operation = Operation::McpHandshake {
                    server: "other".into(),
                    sha256: [0; 32],
                    transport: McpTransport::Http,
                }
            }
        }
        assert_eq!(
            tools
                .check(cwd, &other, Some(granted(&scope)), &policy)
                .await,
            Err(match change {
                0 => Failure::Host,
                4 => Failure::Transport,
                _ => Failure::Denied,
            })
        );
    }
    let mut wrong = scope.clone();
    wrong.host = "other.invalid".into();
    assert!(matches!(
        crate::state::ToolApprovalRequest::repository_preflight(&wrong),
        Err(Failure::Host)
    ));
    assert!(!cwd.join("calls").exists());
}

#[tokio::test]
async fn stdio_requires_compatible_credentials_and_transfers_only_by_environment() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (tools, mut scope) = fixture(cwd);
    let ready = cwd.join("github-mcp-server.ready");
    let marker = format!("'{}'", ready.to_str().unwrap().replace('\'', "'\\''"));
    let server = executable(
        cwd,
        "github-mcp-server",
        &r#"
test "$*" = "stdio --read-only"
test "$GITHUB_PERSONAL_ACCESS_TOKEN" = ghp_fixtureonly
test -z "${GH_TOKEN-}${GITHUB_TOKEN-}"
read -r request
echo ok > "$0.ready"
echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"fixture","version":"1"}}}'
while read -r request; do :; done"#.replace(r#""$0.ready""#, &marker),
    );
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(fs::read(&server).unwrap()).into();

    scope.operation = Operation::McpHandshake {
        server: server.clone(),
        sha256: digest,
        transport: McpTransport::Http,
    };
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Transport));
    assert!(!cwd.join("calls").exists());
    scope.operation = Operation::McpHandshake {
        server: server.clone(),
        sha256: digest,
        transport: McpTransport::Stdio,
    };
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Auth));
    fs::write(cwd.join("credential"), "unsupported").unwrap();
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Transport));
    assert!(!ready.exists());
    fs::write(cwd.join("credential"), "ghp_fixtureonly").unwrap();
    approved(&tools, cwd, &scope).await.unwrap();
    let (prompt, _) = crate::state::ToolApprovalRequest::repository_preflight(&scope).unwrap();
    let approval_signal = crate::runtime::json_handoff::approval_request_signal(&prompt);
    assert!(!prompt.input_preview.contains("fixtureonly"));
    assert!(
        !serde_json::to_string(&approval_signal)
            .unwrap()
            .contains("fixtureonly")
    );
    assert!(ready.exists());
    fs::remove_file(&ready).unwrap();
    executable(
        cwd,
        "github-mcp-server",
        &format!("echo launched > {marker}"),
    );
    let rejected = approved(&tools, cwd, &scope).await.unwrap_err();
    assert_eq!(rejected, Failure::Transport);
    assert!(
        !serde_json::to_string(&rejected.signal("call_1".into()))
            .unwrap()
            .contains("fixtureonly")
    );
    assert!(!ready.exists());
    assert!(
        !fs::read_to_string(cwd.join("calls"))
            .unwrap()
            .contains("fixtureonly")
    );
}

#[tokio::test]
async fn doctor_reports_identity_of_effective_credential_without_disclosing_it() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (mut tools, scope) = fixture(cwd);
    let check = |checks: [(&str, Result<String>); 4]| {
        assert!(!format!("{checks:?}").contains("synthetic-"));
        checks
            .into_iter()
            .find(|(key, _)| *key == "gh authentication")
            .unwrap()
            .1
            .unwrap()
    };
    assert_eq!(
        check(tools.discover(cwd).await),
        "operator via gh configuration"
    );
    tools.environment = Some(|key| {
        Some(
            if key == "GH_TOKEN" {
                "synthetic-primary"
            } else {
                "synthetic-secondary"
            }
            .into(),
        )
    });
    assert_eq!(check(tools.discover(cwd).await), "envaccount via GH_TOKEN");
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Account));
    tools.environment = Some(|key| (key == "GITHUB_TOKEN").then(|| "synthetic-secondary".into()));
    assert_eq!(
        check(tools.discover(cwd).await),
        "secondaccount via GITHUB_TOKEN"
    );
}

mod diagnostics;
