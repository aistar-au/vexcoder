use super::readback::{approved_copy, call, patch, scripted};
use super::*;
use serde_json::json;
use std::fs;

const FIRST: &str = "fn f(){let b=0;use_it(b);}\nfn g(){let early=1;}\n";
const BOTH: &str = "fn f(){let b=0;use_it(b);}\nfn g(){let late=1;}\n";

fn ordered(root: &Path) -> String {
    let one = declared_rename(root);
    fs::write(
        root.join("a.rs"),
        FIRST
            .replace("b=0", "a=0")
            .replace("use_it(b)", "use_it(a)"),
    )
    .unwrap();
    let mut task = one
        .replace("[task]", "[task]\nreadback='between_steps'")
        .replace("in a.rs.", "in a.rs. Then change early to late in a.rs.");
    task.push_str("\n[[task.bindings]]\nfile='a.rs'\nidentifier='early'\nreplacement='late'\nscope={function='g'}");
    task
}

fn read(id: &str) -> Vec<String> {
    call(id, "read_file", json!({"path":"a.rs","offset":1,"limit":1}))
}

#[tokio::test]
async fn an_approved_command_cannot_skip_a_step_or_its_read() {
    for pending in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = ordered(root);
        let mut replies = vec![];
        if pending {
            replies.push(patch("step", FIRST));
        }
        replies.extend([approved_copy(root, "both", BOTH), vec![]]);
        let (mut ctx, _) = scripted(root, replies, None, true);
        let mut driver = EditLoop::new("ordered".into())
            .with_working_dir(root.into())
            .with_max_turns(1);
        let failure = driver
            .run(task, &mut ctx, &CancellationToken::new())
            .await
            .unwrap_err()
            .to_string();
        let reason = if pending {
            "before the required verification read"
        } else {
            "outside the active step"
        };
        assert!(failure.contains(reason), "{failure}");
        assert_eq!(fs::read_to_string(root.join("a.rs")).unwrap(), BOTH);
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn reading_and_editing_in_one_response_needs_another_approval_round() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let task = ordered(root);
    let mut pair = read("verify");
    pair.splice(
        3..3,
        patch("early", BOTH)[1..3]
            .iter()
            .map(|frame| frame.replace("\"index\":0", "\"index\":1")),
    );
    let (mut ctx, script) = scripted(
        root,
        vec![patch("one", FIRST), pair, patch("second", BOTH)],
        None,
        true,
    );
    let result = EditLoop::new("ordered".into())
        .with_working_dir(root.into())
        .with_max_turns(1)
        .run(task, &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    assert!(
        matches!(result, EditLoopOutcome::Success { .. }),
        "{result:?}"
    );
    let requests = script.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(
        serde_json::to_string(&requests[1])
            .unwrap()
            .contains("offset 1")
    );
    assert!(
        serde_json::to_string(&requests[2])
            .unwrap()
            .contains("before continuing")
    );
    assert_eq!(fs::read_to_string(root.join("a.rs")).unwrap(), BOTH);
}

#[tokio::test]
async fn a_required_read_must_follow_the_complete_step_even_in_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let task = ordered(root);
    let replies = vec![
        read("stale"),
        patch("partial", &FIRST.replace("use_it(b)", "use_it(a)")),
        read("mid_edit"),
        patch("step", FIRST),
        call(
            "wrong_lines",
            "read_file",
            json!({"path":"a.rs","offset":2,"limit":1}),
        ),
        patch("skip", BOTH),
        vec![],
    ];
    let (mut ctx, _) = scripted(root, replies, None, true);
    let result = EditLoop::new("ordered".into())
        .with_working_dir(root.into())
        .with_max_turns(1)
        .run(task, &mut ctx, &CancellationToken::new())
        .await
        .unwrap();
    let EditLoopOutcome::MaxTurnsReached {
        last_error: Some(reason),
        ..
    } = result
    else {
        panic!("{result:?}")
    };
    assert!(reason.contains("offset 1"), "{reason}");
    assert_eq!(fs::read_to_string(root.join("a.rs")).unwrap(), FIRST);
    assert!(!root.join("checks").exists());
}

#[test]
fn ordered_read_policy_requires_distinct_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let task = ordered(root);
    for invalid in [
        "[task]\nintent='edit'\ninstruction='Update the files.'\nreadback='each_step'".to_owned(),
        task.replace("between_steps", "typo"),
        task.replace("identifier='early'", "identifier='a'")
            .replace("function='g'", "function='f'"),
    ] {
        assert!(Admission::load(root, &invalid).is_err(), "{invalid}");
    }
    let plain = task.replace("readback='between_steps'\n", "");
    assert!(Admission::load(root, &plain).unwrap().readback.is_none());
    let numbered=plain.replace("instruction='Rename a to b in a.rs. Then change early to late in a.rs.'",
            r#"instruction="1) a.rs, a to b\n2) a.rs, early to late\nVerify each change with read_file.""#);
    assert!(Admission::load(root, &numbered).unwrap().readback.is_some());
    for ordinary in [
        numbered.replace("2)", "3)"),
        numbered.replace("read_file", "another_read_file"),
        numbered.replace("1) a.rs", "1) data.rs"),
    ] {
        assert!(Admission::load(root, &ordinary).unwrap().readback.is_none());
    }
}
