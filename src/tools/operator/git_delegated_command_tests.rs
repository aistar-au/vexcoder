//! Commands of a delegated task: `run_command`, command hooks, `/run` and validation all start
//! through the configured sandbox.
use super::*;
use crate::runtime::sandbox::MacosSandboxExec;
use crate::runtime::{CommandRequest, ConfiguredSandbox};
use crate::runtime::{PassthroughSandbox, SandboxDriver};

fn macos() -> ConfiguredSandbox {
    ConfiguredSandbox::MacosExec(MacosSandboxExec::new(None))
}

fn shell(script: &str, folder: &Path) -> CommandRequest {
    CommandRequest {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        working_dir: Some(folder.into()),
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_delegated_command_writes_only_in_its_own_worktree() {
    use crate::runtime::{CommandRunner, DefaultCommandRunner};

    let delegation = delegation();
    let repo = dunce::canonicalize(delegation.repo.path()).unwrap();
    let leases = repo.join(".vex/state/worktree-leases");
    let record = std::fs::read(leases.join("own.json")).unwrap();
    let head = fixture_out(&delegation.own.path, &["rev-parse", "HEAD"]);
    let link = std::fs::read(delegation.own.path.join(".git")).unwrap();
    let outside = [
        repo.join("from-command"),
        delegation.other.path.join("from-command"),
        repo.join(".git/refs/heads/from-command"),
    ];
    let mut script = String::from("echo ran > from-command\ngit commit -qam Change\n");
    script += "git branch from-command\necho x > .git\n";
    for path in &outside {
        script += &format!("echo x > '{}'\n", path.display());
    }
    script += &format!("rm -rf '{}'\n", repo.join(".git/objects").display());
    script += &format!("echo x > '{}'\n", leases.join("own.json").display());

    let request = macos().wrap(shell(&script, &delegation.own.path)).unwrap();
    let runner = DefaultCommandRunner::new();
    runner.run_one_shot(request).await.unwrap();

    let own = delegation.own.path.join("from-command");
    assert!(own.exists(), "the command did not run");
    for path in &outside {
        assert!(!path.exists(), "written: {}", path.display());
    }
    assert_eq!(std::fs::read(leases.join("own.json")).unwrap(), record);
    assert_eq!(
        std::fs::read(delegation.own.path.join(".git")).unwrap(),
        link
    );
    assert_eq!(
        fixture_out(&delegation.own.path, &["rev-parse", "HEAD"]),
        head
    );
    fixture(&repo, &["fsck", "--connectivity-only"]);
}

#[test]
fn a_delegated_command_needs_a_sandbox_that_confines_it() {
    let delegation = delegation();
    let request = shell("true", &delegation.own.path);
    let passthrough = ConfiguredSandbox::Passthrough(PassthroughSandbox);
    let error = passthrough.wrap(request).err().expect("no sandbox");
    assert!(error.to_string().contains("No command ran"), "{error:#}");
}

#[test]
fn a_lease_that_is_no_longer_active_starts_no_command() {
    let delegation = delegation();
    delegation.record("lifecycle", json!("Releasing"));
    let request = shell("true", &delegation.own.path);
    let error = macos().wrap(request).err().expect("no lease");
    assert!(format!("{error:#}").contains("lease"), "{error:#}");
}

#[test]
fn bound_commands_cannot_change_to_a_second_worktree() {
    let d = delegation();
    let sandbox = macos().bind(&d.own.path);
    let error = sandbox
        .wrap(shell("true", &d.other.path))
        .err()
        .expect("wrong folder");
    assert!(error.to_string().contains("outside the original worktree"));
}

#[test]
fn a_command_of_an_ordinary_folder_starts_as_before() {
    let delegation = delegation();
    let folder = delegation.repo.path();
    let sandbox = ConfiguredSandbox::default();
    let wrapped = sandbox.wrap(shell("true", folder)).unwrap();
    assert_eq!(wrapped.program, "/bin/sh");
    assert_eq!(wrapped.args, shell("true", folder).args);
}

#[cfg(target_os = "macos")]
fn fixture_out(folder: &Path, args: &[&str]) -> Vec<u8> {
    crate::git::run(folder, args).unwrap()
}
