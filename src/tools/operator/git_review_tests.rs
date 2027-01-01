//! What a decision about `git_add` covers at the time the paths are staged.
use super::*;
use serde_json::json;
use std::sync::Arc;

fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    git::run(root.path(), ["init", "-q"]).unwrap();
    for (name, text) in files {
        std::fs::write(root.path().join(name), text).unwrap();
    }
    root
}

/// The operator as it is after the user accepts the review of one `git_add`.
fn approved(root: &Path, asked: &str) -> ToolOperator {
    let mut operator = ToolOperator::new(root.into());
    let review = operator.review_git("git_add", &json!({"path": asked}));
    operator.git_review = review.unwrap().map(Arc::new);
    operator
}

fn staged(root: &Path) -> Vec<String> {
    names(&git::run(root, ["ls-files", "-z"]).unwrap()).unwrap()
}

#[test]
fn a_file_changed_after_approval_is_not_staged() {
    let root = repository(&[("a.txt", "reviewed\n")]);
    let operator = approved(root.path(), "a.txt");
    std::fs::write(root.path().join("a.txt"), "other\n").unwrap();

    let refused = operator.reviewed_add("a.txt").unwrap_err().to_string();

    assert!(refused.contains("changed after approval"), "{refused}");
    assert_eq!(staged(root.path()), Vec::<String>::new());
}

#[test]
fn a_file_removed_after_approval_is_not_staged() {
    let root = repository(&[("a.txt", "reviewed\n")]);
    let operator = approved(root.path(), "a.txt");
    std::fs::remove_file(root.path().join("a.txt")).unwrap();

    let refused = operator.reviewed_add("a.txt").unwrap_err().to_string();

    assert!(refused.contains("changed after approval"), "{refused}");
}

#[cfg(unix)]
#[test]
fn a_mode_or_link_changed_after_approval_is_not_staged() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = repository(&[("run.sh", "true\n"), ("one", ""), ("two", "")]);
    symlink("one", root.path().join("link")).unwrap();
    let script = approved(root.path(), "run.sh");
    let link = approved(root.path(), "link");
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(root.path().join("run.sh"), mode).unwrap();
    std::fs::remove_file(root.path().join("link")).unwrap();
    symlink("two", root.path().join("link")).unwrap();

    assert!(script.reviewed_add("run.sh").is_err());
    assert!(link.reviewed_add("link").is_err());
    assert_eq!(staged(root.path()), Vec::<String>::new());
}

#[test]
fn a_nested_repository_is_refused_before_the_decision() {
    let root = repository(&[]);
    let nested = root.path().join("sub");
    std::fs::create_dir(&nested).unwrap();
    git::run(&nested, ["init", "-q"]).unwrap();
    std::fs::write(nested.join("a.txt"), "1\n").unwrap();
    let operator = ToolOperator::new(root.path().into());

    let refused = operator.review_git("git_add", &json!({"path": "sub"}));

    let refused = format!("{:#}", refused.unwrap_err());
    assert!(refused.contains("nested repository"), "{refused}");
}

/// Spaces at either end are part of a name, and a name beside it stays unstaged. Not every
/// system can make a name that ends in a space.
#[cfg(unix)]
#[test]
fn a_name_with_outer_spaces_is_staged_alone() {
    let root = repository(&[(" lead", "1\n"), ("lead", "2\n"), ("trail ", "3\n")]);
    for name in [" lead", "trail "] {
        approved(root.path(), name).reviewed_add(name).unwrap();
    }

    assert_eq!(staged(root.path()), [" lead", "trail "]);
}

/// Only `.` itself names the whole folder.
#[cfg(unix)]
#[test]
fn a_name_of_a_dot_and_a_space_is_not_the_whole_folder() {
    let root = repository(&[(". ", "1\n"), ("other", "2\n")]);

    approved(root.path(), ". ").reviewed_add(". ").unwrap();

    assert_eq!(staged(root.path()), [". "]);
}
