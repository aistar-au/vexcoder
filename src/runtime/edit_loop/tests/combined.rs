use super::readback::{call, scripted};
use super::*;
use serde_json::json;

const CHECKED: &str = if cfg!(windows) {
    "checked\r\n"
} else {
    "checked\n"
};

#[tokio::test]
async fn combined_edits_verify_the_prepared_bytes() {
    for (name, input) in [
        (
            "edit_file",
            json!({"path":"a.rs","old_str":"let a=0;use_it(a);","new_str":"let b=0;use_it(b);"}),
        ),
        (
            "apply_patch",
            json!({"path":"a.rs","patch":"@@\n-fn f(){let a=0;use_it(a);}\n+fn f(){let b=0;use_it(b);}\n"}),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        let (mut ctx, script) = scripted(
            root,
            vec![
                call("source", "read_file", json!({"path":"a.rs"})),
                call("exact", name, input),
                vec![],
            ],
            None,
            true,
        );
        let result = EditLoop::new("combined".into())
            .with_working_dir(root.into())
            .with_max_turns(1)
            .run(task, &mut ctx, &CancellationToken::new())
            .await;
        assert!(
            matches!(
                result,
                Ok(EditLoopOutcome::Success {
                    validate_passed: true,
                    ..
                })
            ),
            "{name} {result:?}"
        );
        assert_eq!(script.requests.lock().unwrap().len(), 2);
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).unwrap(),
            "fn f(){let b=0;use_it(b);}\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("checks")).unwrap(),
            CHECKED
        );
    }
}

#[tokio::test]
async fn paged_retry_needs_a_delivered_read() {
    for reread in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        let mut responses = vec![
            call("before", "read_file", json!({"path":"a.rs"})),
            call(
                "partial",
                "edit_file",
                json!({"path":"a.rs","old_str":"let a=0","new_str":"let b=0"}),
            ),
            vec![],
        ];
        if reread {
            responses.push(call("current", "read_file", json!({"path":"a.rs"})));
        }
        responses.extend([
            call(
                "finish",
                "edit_file",
                json!({"path":"a.rs","old_str":"use_it(a)","new_str":"use_it(b)"}),
            ),
            vec![],
        ]);
        let (mut ctx, script) = readback::scripted_with_profile(
            root,
            responses,
            None,
            true,
            crate::config::ReadProfile {
                targeted: true,
                ..Default::default()
            },
        );
        let outcome = EditLoop::new("repair".into())
            .with_working_dir(root.into())
            .with_max_turns(2)
            .run(task, &mut ctx, &CancellationToken::new())
            .await
            .unwrap();
        let requests = script.requests.lock().unwrap();
        let last = serde_json::to_string(requests.last().unwrap().last().unwrap()).unwrap();
        if reread {
            assert!(
                matches!(
                    outcome,
                    EditLoopOutcome::Success {
                        validate_passed: true,
                        ..
                    }
                ),
                "{outcome:?} {last}"
            );
            assert_eq!(requests.len(), 5);
            assert!(last.contains("let b=0;use_it(a)"), "{last}");
            assert_eq!(
                std::fs::read_to_string(root.join("a.rs")).unwrap(),
                "fn f(){let b=0;use_it(b);}\n"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("checks")).unwrap(),
                CHECKED
            );
        } else {
            assert!(
                last.contains(r"Rename `a` to `b` in these lines, one line per edit:\n1: fn f(){let b=0;use_it(a);}") && !last.contains("Nothing changed in a.rs."),
                "{last}"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("a.rs")).unwrap(),
                "fn f(){let b=0;use_it(a);}\n"
            );
            assert!(!root.join("checks").exists());
        }
    }
}

/// A fresh page or a repeat read permits the edit. A read past the end does not.
#[tokio::test]
async fn targeted_retry_accepts_a_delivered_page() {
    use super::readback::patch;
    let read = |id: &str, offset: u64| {
        let input = serde_json::json!({"path":"a.rs","offset":offset,"limit":5});
        call(id, "read_file", input)
    };
    for (before_retry, offset, allowed) in [(false, 1, true), (true, 1, true), (false, 90, false)] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.rs");
        registry(root.path());
        std::fs::write(&path, "fn f(){let a=0;use_it(a);}\n").unwrap();
        let partial = "fn f(){let b=0;use_it(a);}\n";
        let exact = "fn f(){let b=0;use_it(b);}\n";
        let mut responses = vec![patch("partial", partial)];
        if before_retry {
            responses.push(read("seen", 1));
        }
        responses.extend([
            vec![],
            read("again", offset),
            patch("complete", exact),
            vec![],
        ]);
        let (mut ctx, _) = readback::scripted_with_profile(
            root.path(),
            responses,
            None,
            true,
            crate::config::ReadProfile {
                targeted: true,
                ..Default::default()
            },
        );
        EditLoop::new("page".into())
            .with_working_dir(root.path().into())
            .with_max_turns(2)
            .run(
                policy("a.rs", "a", "b", "function='f'"),
                &mut ctx,
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            if allowed { exact } else { partial },
            "read before the retry: {before_retry}, offset {offset}"
        );
    }
}
