//! Real Git fixtures shared across architecture layers.
use std::path::Path;
use std::process::Command;

pub(crate) fn init_repo(path: &Path) {
    if path.join(".git").exists() {
        return;
    }
    run(path, &["init", "--initial-branch=main"]);
    run(path, &["config", "user.name", "fixture"]);
    run(path, &["config", "user.email", "fixture@example.invalid"]);
    run(path, &["config", "commit.gpgsign", "false"]);
    run(path, &["config", "core.autocrlf", "false"]);
    std::fs::write(path.join("tracked.txt"), "base\n").unwrap();
    std::fs::write(path.join(".gitignore"), ".vex/\nignored.txt\n").unwrap();
    run(path, &["add", "--", "tracked.txt", ".gitignore"]);
    run(path, &["commit", "-m", "fixture base"]);
}

pub(crate) fn run(path: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.current_dir(path).args(args);
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_NAMESPACE",
        "GIT_SHALLOW_FILE",
        "GIT_IMPLICIT_WORK_TREE",
    ] {
        command.env_remove(key);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "Git fixture command failed: {:?}",
        output.status
    );
}
