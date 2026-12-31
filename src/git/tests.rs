use super::*;
use crate::runtime::worktree_lease::WorktreeLeaseManager;
use crate::test_support::git::{init_repo, run as fixture};
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::tempdir;

struct FixtureSandbox(bool, AtomicUsize);
impl GitSandbox for FixtureSandbox {
    fn supports_process_tree(&self, _: &GitRequest<'_>) -> bool {
        self.0
    }
    fn spawn(&self, request: &GitRequest<'_>, mut command: Command) -> Result<Child> {
        self.1.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            command.as_std().get_current_dir(),
            Some(request.lease.path.as_path())
        );
        assert!(command.as_std().get_args().eq(request.argv.iter()));
        Ok(command.spawn()?)
    }
}

#[tokio::test]
async fn scope_policy_and_lease_checked_before_delegating() {
    let repo = tempdir().unwrap();
    init_repo(repo.path());
    let state = tempdir().unwrap();
    let manager = WorktreeLeaseManager::new(repo.path(), state.path());
    let lease = manager
        .lease_for_task("task", None, "worker", &manager.base_oid().unwrap())
        .unwrap();
    let argv = vec!["rev-parse".into(), "--show-toplevel".into()];
    let request = || GitRequest {
        lease: &lease,
        argv: &argv,
    };
    let approval = || GitApproval {
        lease_id: lease.lease_id.clone(),
        owner_id: lease.owner_id.clone(),
        task_id: lease.task_id.clone(),
        argv: argv.clone(),
    };
    let mut boundary = FixtureSandbox(false, AtomicUsize::new(0));
    assert!(
        invoke(&manager, request(), Some(approval()), &boundary)
            .await
            .is_err()
    );
    boundary.0 = true;
    assert!(invoke(&manager, request(), None, &boundary).await.is_err());
    let mut wrong = approval();
    wrong.argv.push("--quiet".into());
    assert!(
        invoke(&manager, request(), Some(wrong), &boundary)
            .await
            .is_err()
    );
    let mut unsupported = approval();
    unsupported.argv = vec!["credential".into(), "fill".into()];
    let denied = unsupported.argv.clone();
    assert!(
        invoke(
            &manager,
            GitRequest {
                lease: &lease,
                argv: &denied
            },
            Some(unsupported),
            &boundary
        )
        .await
        .is_err()
    );
    let mut forged = lease.clone();
    forged.path = repo.path().into();
    assert!(
        invoke(
            &manager,
            GitRequest {
                lease: &forged,
                argv: &argv
            },
            Some(approval()),
            &boundary
        )
        .await
        .is_err()
    );
    assert_eq!(boundary.1.load(Ordering::SeqCst), 0);
    let bytes = invoke(&manager, request(), Some(approval()), &boundary)
        .await
        .unwrap();
    assert_eq!(bytes, run(&lease.path, &argv).unwrap());
    assert_eq!(boundary.1.load(Ordering::SeqCst), 1);
    assert_eq!(
        identity(&lease.path).unwrap(),
        (lease.path.clone(), lease.common_dir.clone())
    );
    assert_eq!(head(&lease.path).unwrap(), lease.base_oid);
    manager.release("task").unwrap();
    assert!(
        invoke(&manager, request(), Some(approval()), &boundary)
            .await
            .is_err()
    );
    assert_eq!(boundary.1.load(Ordering::SeqCst), 1);
}

#[test]
fn submodule_is_its_own_root_with_distinct_common_directory() {
    let parent = tempdir().unwrap();
    let nested = tempdir().unwrap();
    init_repo(parent.path());
    init_repo(nested.path());
    fixture(
        parent.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--",
            nested.path().to_str().unwrap(),
            "sub",
        ],
    );
    let sub = parent.path().join("sub");
    let (root, common) = identity(&sub).unwrap();
    assert_eq!(root, dunce::canonicalize(&sub).unwrap());
    assert_ne!(common, identity(parent.path()).unwrap().1);
    assert_eq!(head(&sub).unwrap(), head(nested.path()).unwrap());
}

#[test]
fn effective_config_and_remote_names_do_not_expose_credentials() {
    let tmp = tempdir().unwrap();
    let cwd = tmp.path();
    init_repo(cwd);
    fixture(cwd, &["config", "credential.helper", "fixture-helper"]);
    let ssh = "ssh -o BatchMode=yes -F fixture.conf";
    fixture(cwd, &["config", "core.sshCommand", ssh]);
    assert_eq!(
        text(cwd, &["config", "--get", "core.sshCommand"]).unwrap(),
        ssh
    );
    fixture(
        cwd,
        &[
            "remote",
            "add",
            "upstream",
            "https://token@example.invalid/repo",
        ],
    );
    assert_eq!(
        text(cwd, &["config", "--get", "credential.helper"]).unwrap(),
        "fixture-helper"
    );
    assert_eq!(text(cwd, &["remote"]).unwrap(), "upstream");
    let output = output(cwd, ["rev-parse", "--verify", "private-token"]).unwrap();
    assert!(!output.status.success());
    assert!(!output.stderr.is_empty());
    assert!(output.stdout.is_empty());
    assert!(!checked(output).unwrap_err().to_string().contains("token"));
}

#[tokio::test]
async fn exhausted_deadline_prevents_spawn() {
    let tmp = tempdir().unwrap();
    let err = capture(tmp.path(), ["init"], Duration::ZERO)
        .await
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::TimedOut
    );
    assert!(!tmp.path().join(".git").exists());
}

#[tokio::test]
async fn bounds_streams_without_truncating_success() {
    assert_eq!(bounded(&b"abc"[..]).await.unwrap(), b"abc");
    assert!(bounded(tokio::io::repeat(1)).await.is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn hook_descendants_stop_on_timeout_and_cancellation() {
    use std::os::unix::fs::PermissionsExt;
    use tokio::time::{sleep, timeout};
    for cancel in [true, false] {
        let tmp = tempdir().unwrap();
        let cwd = tmp.path();
        init_repo(cwd);
        let hook = cwd.join(".git/hooks/pre-commit");
        std::fs::write(
            &hook,
            b"#!/bin/sh\ntouch started\nsleep 1\ntouch unexpected\n",
        )
        .unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let args = ["commit", "--allow-empty", "-m", "bounded"];
        if cancel {
            let path = cwd.to_owned();
            let task = tokio::spawn(async move { capture(&path, args, TIMEOUT).await });
            timeout(Duration::from_secs(5), async {
                while !cwd.join("started").exists() {
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
        } else {
            let err = capture(cwd, args, Duration::from_millis(500))
                .await
                .unwrap_err();
            assert_eq!(
                err.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::TimedOut
            );
        }
        assert!(cwd.join("started").exists());
        sleep(Duration::from_millis(1100)).await;
        assert!(!cwd.join("unexpected").exists());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_git_reports_an_open_pipe_after_exit() {
    use std::os::unix::fs::PermissionsExt;
    use tokio::time::{Instant, timeout};

    let tmp = tempdir().unwrap();
    let cwd = tmp.path();
    init_repo(cwd);
    let hook = cwd.join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\nsleep 20 &\nexit 0\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let start = Instant::now();
    let result = timeout(
        Duration::from_secs(8),
        capture(
            cwd,
            ["commit", "--allow-empty", "-m", "bounded"],
            Duration::from_secs(20),
        ),
    )
    .await
    .expect("Git waited for an open pipe after exiting");
    assert!(start.elapsed() >= Duration::from_secs(5));
    assert!(result.unwrap_err().to_string().contains("pipe stayed open"));
}

/// Let Git finish its cleanup before the caller handles the deadline.
#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_git_waits_for_the_stop_handler() {
    use tokio::time::{sleep, timeout};

    let tmp = tempdir().unwrap();
    let cwd = tmp.path();
    let mut process = Command::new("sh");
    process
        .current_dir(cwd)
        .args(["-c", "trap 'sleep 0.05; echo finished > receipt; exit 0' TERM; touch ready; while :; do sleep 1; done"])
        .process_group(0)
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = process.spawn().unwrap();
    timeout(Duration::from_secs(5), async {
        while !cwd.join("ready").exists() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let err = collect(child, Duration::from_millis(50)).await.unwrap_err();
    assert_eq!(
        err.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::TimedOut
    );
    assert_eq!(
        std::fs::read_to_string(cwd.join("receipt")).unwrap(),
        "finished\n"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_git_drains_after_the_caller_leaves() {
    use tokio::time::{sleep, timeout};

    let tmp = tempdir().unwrap();
    let cwd = tmp.path();
    let child = Command::new("sh")
        .current_dir(cwd)
        .args(["-c", "trap 'dd if=/dev/zero bs=1024 count=128 2>/dev/null && echo drained > receipt; exit 0' TERM; touch ready; while :; do sleep 1; done"])
        .process_group(0)
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = tokio::spawn(collect(child, Duration::from_secs(30)));
    let wait_for = |name: &'static str| async move {
        timeout(Duration::from_secs(5), async {
            while !cwd.join(name).exists() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
    };
    wait_for("ready").await.unwrap();
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    wait_for("receipt")
        .await
        .expect("the stop handler could not drain stdout");
    assert_eq!(
        std::fs::read_to_string(cwd.join("receipt")).unwrap(),
        "drained\n"
    );
}
