use super::*;
use crate::test_support::git::{init_repo, run};
use crate::tools::ToolOperator;

#[test]
fn staged_paths_exclude_clean_unstaged_and_untracked() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    std::fs::write(root.join("tracked.txt"), "unstaged").unwrap();
    std::fs::write(root.join("new"), "untracked").unwrap();
    assert!(read_staged_paths(root).unwrap().is_empty());
}

#[test]
fn operator_discovers_nested_root_and_rejects_options() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    let nested = root.join("sub");
    std::fs::create_dir(&nested).unwrap();
    let op = ToolOperator::new(nested);
    assert_eq!(
        dunce::canonicalize(op.repo_root().unwrap()).unwrap(),
        dunce::canonicalize(root).unwrap()
    );
    assert!(op.git_show("HEAD").is_ok());
    assert!(op.git_show("--pretty=raw").is_err());
}

#[test]
fn operator_respects_configured_signing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    run(root, &["config", "commit.gpgsign", "true"]);
    run(
        root,
        &["config", "gpg.program", "missing-signing-program-465"],
    );
    std::fs::write(root.join("tracked.txt"), "change").unwrap();
    let op = ToolOperator::new(root.into());
    op.git_add("tracked.txt").unwrap();
    assert!(op.git_commit("requires signing").is_err());
}

#[test]
fn operator_rejects_bare_and_nonrepo() {
    let tmp = tempfile::tempdir().unwrap();
    let op = ToolOperator::new(tmp.path().into());
    assert!(op.repo_root().is_err());
    run(tmp.path(), &["init", "--bare"]);
    assert!(op.repo_root().is_err());
}

#[test]
fn unborn_empty_then_staged_and_rename_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    run(p, &["init", "--initial-branch=main"]);
    assert!(read_staged_paths(p).unwrap().is_empty());
    let name = "two words";
    std::fs::write(p.join(name), "one").unwrap();
    run(p, &["add", "--", name]);
    assert_eq!(read_staged_paths(p).unwrap(), [PathBuf::from(name)]);
    run(p, &["config", "user.name", "local"]);
    run(p, &["config", "user.email", "local@example.invalid"]);
    run(p, &["config", "commit.gpgsign", "false"]);
    run(p, &["commit", "-m", "base"]);
    #[cfg(unix)]
    let to = "-new\nline\t path";
    #[cfg(not(unix))]
    let to = "-new path";
    run(p, &["mv", "--", name, to]);
    let rollup = collect_git_rollup(p.into(), 5000, 10).unwrap();
    assert_eq!(rollup.committer_name.as_deref(), Some("local"));
    assert_eq!(rollup.staged_paths, [PathBuf::from(to)]);
    let entries = rollup.parsed_status.unwrap().entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, to);
    assert_eq!(entries[0].index, 'R');
}

#[test]
fn unresolved_conflicts_are_not_staged_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    init_repo(p);
    run(p, &["checkout", "-b", "other"]);
    for (branch, value) in [("other", "one"), ("main", "two")] {
        run(p, &["checkout", branch]);
        std::fs::write(p.join("tracked.txt"), value).unwrap();
        run(p, &["commit", "-am", value]);
    }
    assert!(git::run(p, ["merge", "other"]).is_err());
    let rollup = collect_git_rollup(p.into(), 5000, 10).unwrap();
    assert!(!rollup.has_staged_changes());
    assert!(rollup.has_working_tree_changes());
    let entry = &rollup.parsed_status.unwrap().entries[0];
    assert_eq!((entry.index, entry.worktree), ('U', 'U'));
}

#[test]
fn a_status_keeps_both_columns_of_its_first_line() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    std::fs::write(root.join("tracked.txt"), "changed\n").unwrap();
    let op = ToolOperator::new(root.into());
    // " M" is changed and not staged. "M" in the first column would mean staged.
    assert_eq!(op.git_status(true, None).unwrap(), " M tracked.txt");
}

#[test]
fn a_path_with_brackets_names_only_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    for name in ["note[1].txt", "note1.txt"] {
        std::fs::write(root.join(name), name).unwrap();
    }
    let op = ToolOperator::new(root.into());
    op.git_add("note[1].txt").unwrap();
    assert_eq!(
        read_staged_paths(root).unwrap(),
        [PathBuf::from("note[1].txt")]
    );
    let diff = op.git_diff(true, Some("note[1].txt")).unwrap();
    assert!(diff.contains("+note[1].txt"), "{diff}");
    op.git_add("note1.txt").unwrap();
    let status = op.git_status(true, Some("note[1].txt")).unwrap();
    assert!(!status.contains("note1.txt"), "{status}");
}

// Windows removes the spaces at the end of a name.
#[cfg(unix)]
#[test]
fn a_path_keeps_the_spaces_in_its_name() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    std::fs::write(root.join("lead.txt"), "other").unwrap();
    std::fs::write(root.join(" lead.txt"), "asked for").unwrap();
    let op = ToolOperator::new(root.into());
    op.git_add(" lead.txt").unwrap();
    assert_eq!(
        read_staged_paths(root).unwrap(),
        [PathBuf::from(" lead.txt")]
    );
}

#[cfg(unix)]
#[test]
fn a_commit_hook_can_still_use_a_pattern() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init_repo(root);
    let hook = root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        "#!/bin/sh\ngit diff --cached --name-only -- '*.txt' | grep -q tracked\n",
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(root.join("tracked.txt"), "changed\n").unwrap();
    let op = ToolOperator::new(root.into());
    op.git_add("tracked.txt").unwrap();
    op.git_commit("a hook that reads a pattern").unwrap();
}
