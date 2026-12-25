#[cfg(test)]
mod tool_tests {
    use super::super::PulseToolPolicy;
    use crate::state::conversation::tools::validation::{
        is_test_target_path, tests_only_mutation_conflict_prompt,
    };
    use serde_json::json;

    #[test]
    fn test_tests_only_policy_allows_rust_tests_module_paths() {
        let input = json!({
            "path": "src/state/conversation/tests/mod.rs",
            "content": "#[test]\nfn keeps_guard_happy() {}\n",
        });

        assert_eq!(
            tests_only_mutation_conflict_prompt(
                PulseToolPolicy::TestsOnlyMutations,
                "write_file",
                &input,
            ),
            None
        );
        assert!(is_test_target_path("src/state/conversation/tests/mod.rs"));
        assert!(is_test_target_path("src/runtime/test.rs"));
    }

    #[test]
    fn test_tests_only_policy_blocks_apply_patch_source_paths() {
        let input = json!({
            "path": "src/lib.rs",
            "patch": "@@ -1 +1 @@\n-old\n+pub fn answer() -> i32 { 42 }\n",
        });

        let message = tests_only_mutation_conflict_prompt(
            PulseToolPolicy::TestsOnlyMutations,
            "apply_patch",
            &input,
        )
        .expect("apply_patch against src/ should be rejected");
        assert!(message.contains("src/lib.rs"));
    }

    #[test]
    fn test_tests_only_policy_parses_apply_patch_diff_headers_when_path_missing() {
        let input = json!({
            "patch": "\
        diff --git a/src/lib.rs b/src/lib.rs\n\
        --- a/src/lib.rs\n\
        +++ b/src/lib.rs\n\
        @@ -1 +1 @@\n\
        -old\n\
        +new\n"
        });

        let message = tests_only_mutation_conflict_prompt(
            PulseToolPolicy::TestsOnlyMutations,
            "apply_patch",
            &input,
        )
        .expect("diff headers should still identify the blocked source file");
        assert!(message.contains("src/lib.rs"));
    }
}
