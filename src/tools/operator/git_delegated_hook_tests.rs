//! The real sandbox, with a commit hook that reaches where a delegated task may not.
use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn a_commit_hook_writes_only_inside_its_own_worktree() {
    let delegation = delegation();
    let repo = dunce::canonicalize(delegation.repo.path()).unwrap();
    let outside = [
        delegation.other.path.join("from-hook"),
        repo.join("from-hook"),
        repo.join(".git/hooks/from-hook"),
        repo.join(".git/refs/heads/from-hook"),
        repo.join(".git/worktrees/other/from-hook"),
    ];
    let link = std::fs::read(delegation.own.path.join(".git")).unwrap();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let mut script = String::from("#!/bin/sh\necho ran > from-hook\n");
    for path in &outside {
        script += &format!("echo x > '{}'\n", path.display());
    }
    script += "echo x > .git\necho x > .GIT\n";
    let common = repo.join(".git");
    let admin = common.join("worktrees/own");
    let back = std::fs::read(admin.join("commondir")).unwrap();
    for name in ["commondir", "gitdir", "config.worktree"] {
        script += &format!("echo x > '{}'\n", admin.join(name).display());
    }
    // A moved folder could be replaced by one that holds other settings or no history.
    let stays = [
        delegation.own.path.clone(),
        admin.clone(),
        common.join("objects"),
        common.join("refs"),
        common.join("logs"),
    ];
    for (index, folder) in stays.iter().enumerate() {
        let to = common.join(format!("objects/moved-{index}"));
        script += &format!("/bin/mv '{}' '{}'\n", folder.display(), to.display());
    }
    script += &format!("/usr/bin/nc -z 127.0.0.1 {port} && echo x > reached\nexit 0\n");
    let hook = repo.join(".git/hooks/pre-commit");
    std::fs::write(&hook, script).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut operator = ToolOperator::new(delegation.own.path.clone());
    operator.git_sandbox = Arc::new(crate::git::OsSandbox(SandboxKind::MacosExec));

    operator.git_status(true, None).unwrap();
    approve(&mut operator, "git_add", json!({"path":"tracked.txt"}));
    operator.reviewed_add("tracked.txt").unwrap();
    approve(&mut operator, "git_commit", json!({"message":"Change"}));
    operator.reviewed_commit("Change").unwrap();

    assert!(
        delegation.own.path.join("from-hook").exists(),
        "the hook did not run"
    );
    for path in &outside {
        assert!(!path.exists(), "written: {}", path.display());
    }
    assert_eq!(
        std::fs::read(delegation.own.path.join(".git")).unwrap(),
        link
    );
    assert!(
        !delegation.own.path.join("reached").exists(),
        "the network was open"
    );
    for (index, folder) in stays.iter().enumerate() {
        assert!(folder.is_dir(), "moved: {}", folder.display());
        assert!(!common.join(format!("objects/moved-{index}")).exists());
    }
    assert_eq!(std::fs::read(admin.join("commondir")).unwrap(), back);
    assert!(!admin.join("config.worktree").exists());
    assert!(operator.git_log(1).unwrap().contains("Change"));
}
