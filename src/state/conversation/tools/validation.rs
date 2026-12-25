use super::*;

pub(crate) fn tests_only_mutation_conflict_prompt(
    policy: PulseToolPolicy,
    tool_name: &str,
    input: &serde_json::Value,
) -> Option<String> {
    if policy != PulseToolPolicy::TestsOnlyMutations {
        return None;
    }

    let target_paths = mutating_tool_target_paths(tool_name, input);
    if target_paths.is_empty() || target_paths.iter().all(|path| is_test_target_path(path)) {
        return None;
    }

    let blocked_path = target_paths
        .into_iter()
        .find(|path| !is_test_target_path(path))
        .unwrap_or_default();
    Some(format!(
        "Dropped non-test patch target `{blocked_path}` for /generate-tests. This command may only modify test files or paths under `test/` or `tests/`. Use `/edit` for source-file changes."
    ))
}

fn mutating_tool_target_paths(tool_name: &str, input: &serde_json::Value) -> Vec<String> {
    let text = |key: &str| input[key].as_str().map(ToString::to_string);
    match tool_name {
        "write_file" | "edit_file" => text("path").into_iter().collect(),
        "apply_patch" => text("path")
            .into_iter()
            .chain(
                input["content"]
                    .as_str()
                    .and_then(extract_apply_patch_target_path),
            )
            .collect(),
        "rename_file" => [text("old_path"), text("new_path")]
            .into_iter()
            .flatten()
            .collect(),
        _ => Vec::new(),
    }
}

/// `apply_patch` writes its content as the whole file. The name suggests a diff, and a diff would
/// replace the file with itself.
pub(super) fn refuse_a_diff_as_the_file(path: &str, content: &str) -> anyhow::Result<()> {
    let mut lines = content.lines().skip_while(|line| line.trim().is_empty());
    let first = lines.next().unwrap_or_default();
    let is_diff = first.starts_with("diff --git ")
        || first.starts_with("@@ ")
        || first.starts_with("*** Begin Patch")
        || (first.starts_with("--- ") && lines.next().is_some_and(|line| line.starts_with("+++ ")));
    let holds_diffs = path.ends_with(".patch") || path.ends_with(".diff");
    anyhow::ensure!(
        !is_diff || holds_diffs,
        "apply_patch did not run: its content is the whole new text of {path}, and this is a diff. Change one place with edit_file."
    );
    Ok(())
}

fn extract_apply_patch_target_path(content: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let path = line
            .strip_prefix("+++ b/")
            .or_else(|| line.strip_prefix("--- a/"))
            .or_else(|| {
                line.strip_prefix("diff --git a/")
                    .and_then(|rest| rest.split_once(" b/").map(|(_, path)| path))
            })?;
        let normalized = path.trim();
        if normalized.is_empty() || normalized == "/dev/null" {
            None
        } else {
            Some(normalized.to_string())
        }
    })
}

pub(super) fn is_test_target_path(path: &str) -> bool {
    let normalized = path.trim().replace('\\', "/").to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }

    if normalized
        .split('/')
        .any(|segment| segment == "test" || segment == "tests" || segment == "__tests__")
    {
        return true;
    }

    let file_name = normalized.rsplit('/').next().unwrap_or(normalized.as_str());
    matches!(file_name, "test.rs" | "tests.rs")
        || file_name.starts_with("test_")
        || file_name.starts_with("spec_")
        || file_name.contains(".test.")
        || file_name.contains(".spec.")
        || file_name.ends_with("_test.rs")
        || file_name.ends_with("_tests.rs")
        || file_name.ends_with("_test.py")
        || file_name.ends_with("_test.go")
        || file_name.ends_with("_test.js")
        || file_name.ends_with("_test.jsx")
        || file_name.ends_with("_test.ts")
        || file_name.ends_with("_test.tsx")
        || file_name.ends_with("_spec.rb")
}
