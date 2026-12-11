use super::*;

#[test]
fn unicode_task_owner_and_repository_paths_preserve_identity() {
    let parent = tempfile::tempdir().unwrap();
    let repo = parent.path().join("données 日本語");
    std::fs::create_dir(&repo).unwrap();
    init_repo(&repo);
    let state = parent.path().join("état local");
    let manager = WorktreeLeaseManager::new(&repo, state);
    let lease = manager
        .lease_for_task(
            "tâche 日本語",
            Some("parent"),
            "réviseur 日本語",
            &manager.base_oid().unwrap(),
        )
        .unwrap();
    assert_eq!(manager.load(&lease.task_id).unwrap(), lease);
    assert_eq!(git::head(&lease.path).unwrap(), lease.base_oid);
    manager.release(&lease.task_id).unwrap();
}

#[test]
fn tracked_instructions_config_skills_and_cwd_follow_the_worktree() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.repo.path().join(".vex")).unwrap();
    std::fs::create_dir_all(f.repo.path().join(".agents/skills")).unwrap();
    std::fs::write(f.repo.path().join("AGENTS.md"), "Use the task workspace.\n").unwrap();
    std::fs::write(
        f.repo.path().join(".vex/agents.toml"),
        "[[agents]]\nname = \"worker\"\nisolation = \"worktree\"\n",
    )
    .unwrap();
    std::fs::write(
        f.repo.path().join(".agents/skills/registry.toml"),
        "skills = []\n",
    )
    .unwrap();
    git::run(
        f.repo.path(),
        [
            "add",
            "-f",
            "--",
            "AGENTS.md",
            ".vex/agents.toml",
            ".agents/skills/registry.toml",
        ],
    )
    .unwrap();
    git::run(f.repo.path(), ["commit", "-m", "workspace inputs"]).unwrap();
    let lease = f.lease("task-config");
    std::fs::write(
        f.repo.path().join("AGENTS.md"),
        "Parent-only instructions.\n",
    )
    .unwrap();
    let instructions =
        crate::runtime::project_instructions::load_instructions_for_workspace(&lease.path, 4096);
    assert!(instructions.content.contains("Use the task workspace."));
    assert_eq!(instructions.manifest[0].path, Path::new("AGENTS.md"));
    assert!(!instructions.content.contains("Parent-only instructions."));
    assert_eq!(
        crate::agents::load_agents_config(&lease.path)
            .unwrap()
            .unwrap()
            .agent_profiles[0]
            .name,
        "worker"
    );
    assert!(
        crate::skills::SkillsRegistry::load(&lease.path)
            .unwrap()
            .skills
            .is_empty()
    );
    assert_eq!(git::identity(&lease.path).unwrap().0, lease.path);
    f.manager.release(&lease.task_id).unwrap();
}

#[cfg(unix)]
#[test]
fn native_checkout_hook_uses_the_task_cwd() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let hook = f.repo.path().join(".git/hooks/post-checkout");
    std::fs::write(&hook, "#!/bin/sh\npwd > hook-cwd.txt\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let lease = f.lease("task-hook");
    let cwd = std::fs::read_to_string(lease.path.join("hook-cwd.txt")).unwrap();
    assert_eq!(dunce::canonicalize(cwd.trim()).unwrap(), lease.path);
    assert!(f.manager.release(&lease.task_id).is_err());
    std::fs::remove_file(lease.path.join("hook-cwd.txt")).unwrap();
    f.manager.release(&lease.task_id).unwrap();
}
