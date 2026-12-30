use super::*;
use crate::state::conversation::{core::CompletedToolCall, results::RoundResults};
use tokio::time::{sleep, timeout};

const LIMIT: Duration = Duration::from_millis(250);

async fn started_write(
    name: &str,
    mut input: serde_json::Value,
    cancel: bool,
    late: bool,
) -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("a.rs"), "original\nkeep\n")?;
    if matches!(name, "write_file" | "apply_patch") {
        input["content"] = json!("approved\nkeep\n");
    }
    let mut op = ToolOperator::new(dir.path().into());
    let approved = op.approval_files(name, &input)?;
    let (entered, mut started) = mpsc::unbounded_channel();
    let (release, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(Some(resume));
    op.after_claim = Some(Arc::new(move || {
        let first = resume.lock().unwrap().take();
        entered.send(()).unwrap();
        if let Some(first) = first {
            let _ = first.recv_timeout(Duration::from_secs(8));
        }
    }));
    let mut manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        op,
    );
    let token = tokio_util::sync::CancellationToken::new();
    let turns = manager.set_cancel(token.clone());
    let call = checked_read("started", name, input)?;
    let result = {
        let mut produced = Produced::default();
        let run = manager.execute_approved(&mut produced, &call, LIMIT, None, approved);
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("{name} ended before the write: {result:?}"),
            event = started.recv() => event.unwrap(),
        }
        if cancel {
            token.cancel();
        }
        let first = if cancel { Duration::ZERO } else { LIMIT };
        assert!(
            timeout(first + Duration::from_millis(50), &mut run)
                .await
                .is_err(),
            "{name} lost the started write, cancel={cancel}"
        );
        if !late {
            release.send(())?;
        }
        timeout(LIMIT + Duration::from_millis(100), run)
            .await
            .unwrap_or_else(|_| panic!("{name} still waiting, cancel={cancel}"))
    };
    if !late {
        result?;
        assert!(turns.try_write().is_ok());
        let file = if matches!(name, "write_file" | "rename_file") {
            "b.rs"
        } else {
            "a.rs"
        };
        let expected = if name == "rename_file" {
            "original"
        } else {
            "approved"
        };
        assert!(fs::read_to_string(dir.path().join(file))?.starts_with(expected));
        return Ok(());
    }
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("write started") && error.contains("unknown") && error.contains("read_file"),
        "{error}"
    );
    assert!(turns.try_write().is_err());
    manager.set_cancel(tokio_util::sync::CancellationToken::new());
    {
        let next = checked_read(
            "next",
            "write_file",
            json!({"path":"other.rs","content":"next"}),
        )?;
        let mut output = Produced::default();
        let next = manager.execute_approved(
            &mut output,
            &next,
            Duration::from_secs(3),
            None,
            Default::default(),
        );
        tokio::pin!(next);
        tokio::select! {
            result = &mut next => panic!("next write finished early: {result:?}"),
            _ = started.recv() => panic!("overlapping writes"),
            _ = sleep(Duration::from_millis(40)) => {}
        }
        release.send(())?;
        next.await?;
        assert_eq!(started.try_recv(), Ok(()));
    }
    manager.tool_operator.begin_pulse();
    let path = if matches!(name, "write_file" | "rename_file") {
        "b.rs"
    } else {
        "a.rs"
    };
    let old = if name == "rename_file" {
        "original"
    } else {
        "approved"
    };
    let error = manager
        .tool_operator
        .edit_file(path, old, "other")
        .unwrap_err();
    assert!(error.to_string().contains("read_file"), "{error}");
    let input = json!({"path": format!("./{path}")});
    let read = checked_read("fresh", "read_file", input.clone())?;
    let mut produced = Produced::default();
    let text = manager
        .execute_with_evidence(&mut produced, &read, Duration::from_secs(3), None)
        .await?;
    let fresh = CompletedToolCall::new("fresh", "read_file", &input, Ok(text), produced);
    manager.complete_call(fresh, &mut RoundResults::new(true, 2048), None);
    manager.accept_results();
    manager.tool_operator.edit_file(path, old, "other")?;
    assert!(fs::read_to_string(dir.path().join(path))?.starts_with("other"));
    Ok(())
}

#[tokio::test]
async fn started_writes_report_unknown_and_retain_the_turn() -> Result<()> {
    for cancel in [false, true] {
        for (name, input) in cases() {
            started_write(name, input, cancel, true).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn started_writes_return_the_real_result_within_the_extra_limit() -> Result<()> {
    for cancel in [false, true] {
        for (name, input) in cases() {
            started_write(name, input, cancel, false).await?;
        }
    }
    Ok(())
}

fn affected_paths() -> impl Iterator<Item = (&'static str, serde_json::Value, &'static str)> {
    cases()
        .into_iter()
        .map(|(name, input)| {
            let path = if name == "write_file" { "b.rs" } else { "a.rs" };
            (name, input, path)
        })
        .chain(std::iter::once((
            "rename_file",
            json!({"old_path":"a.rs","new_path":"b.rs"}),
            "b.rs",
        )))
}

#[test]
fn unknown_write_requires_read_before_approval() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("a.rs"), "original")?;
    for (name, input, path) in affected_paths() {
        let mut op = ToolOperator::new(dir.path().into());
        op.uncertain_write(&json!({"path":format!("./{path}")}));
        op.begin_pulse();
        let error = op.approval_files(name, &input).expect_err(name).to_string();
        assert!(
            error.contains("read_file") && error.contains(path),
            "{name}: {error}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn unknown_write_requires_read_before_every_direct_write() -> Result<()> {
    for (name, input, path) in affected_paths() {
        let dir = TempDir::new()?;
        let a = dir.path().join("a.rs");
        let b = dir.path().join("b.rs");
        fs::write(&a, "original\nkeep\n")?;
        fs::write(&b, "destination")?;
        let op = ToolOperator::new(dir.path().into());
        let approved = op.approval_files(name, &input)?;
        op.uncertain_write(&json!({"path":format!("./{path}")}));
        let mut manager = ConversationManager::new(
            ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
            op,
        );
        manager.tool_operator.begin_pulse();
        let call = checked_read("next", name, input.clone())?;
        let timeout = Duration::from_secs(3);
        let error = manager
            .execute_approved(&mut Produced::default(), &call, timeout, None, approved)
            .await
            .expect_err(name)
            .to_string();
        assert!(
            error.contains("read_file") && error.contains(path),
            "{name}: {error}"
        );
        let error = manager
            .execute_with_evidence(&mut Produced::default(), &call, timeout, None)
            .await
            .expect_err(name)
            .to_string();
        assert!(
            error.contains("read_file") && error.contains(path),
            "{name}: {error}"
        );
        assert_eq!(fs::read_to_string(&a)?, "original\nkeep\n");
        assert_eq!(fs::read_to_string(&b)?, "destination");
        let args = json!({"path":path});
        let read = checked_read("fresh", "read_file", args.clone())?;
        let mut produced = Produced::default();
        let text = manager
            .execute_with_evidence(&mut produced, &read, timeout, None)
            .await?;
        manager.complete_call(
            CompletedToolCall::new("fresh", "read_file", &args, Ok(text), produced),
            &mut RoundResults::new(true, 2048),
            None,
        );
        manager.accept_results();
        let files = manager.tool_operator.approval_files(name, &input)?;
        manager
            .execute_approved(&mut Produced::default(), &call, timeout, None, files)
            .await?;
        match name {
            "rename_file" => {
                assert!(!a.exists());
                assert_eq!(fs::read_to_string(&b)?, "original\nkeep\n");
            }
            "write_file" => {
                // Replacing an existing file still needs a patch decision.
                assert_eq!(fs::read_to_string(&b)?, "destination");
            }
            "edit_file" => assert_eq!(fs::read_to_string(&a)?, "approved\nkeep\n"),
            "apply_patch" => assert_eq!(fs::read_to_string(&a)?, "approved"),
            _ => unreachable!(),
        }
    }
    Ok(())
}
