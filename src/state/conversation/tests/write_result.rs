use super::*;
use crate::state::conversation::core::Produced;
use std::{fs, sync::Mutex};

fn cases() -> [(&'static str, serde_json::Value); 4] {
    [
        ("apply_patch", json!({"path":"a.rs","content":"approved"})),
        (
            "edit_file",
            json!({"path":"a.rs","old_str":"original","new_str":"approved"}),
        ),
        ("write_file", json!({"path":"b.rs","content":"approved"})),
        ("rename_file", json!({"old_path":"a.rs","new_path":"b.rs"})),
    ]
}

async fn held_write(name: &str, input: serde_json::Value, cancel: bool) -> Result<bool> {
    let dir = TempDir::new()?;
    let a = dir.path().join("a.rs");
    let b = dir.path().join("b.rs");
    fs::write(&a, "original\nkeep\n")?;
    let mut op = ToolOperator::new(dir.path().into());
    let approved = op.approval_files(name, &input)?;
    let (entered, mut started) = mpsc::unbounded_channel();
    let (release, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(resume);
    op.before_persist = Some(Arc::new(move || {
        entered.send(()).unwrap();
        resume
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(8))
            .unwrap();
    }));
    let mut manager = ConversationManager::new(
        ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
        op,
    );
    let token = tokio_util::sync::CancellationToken::new();
    let turns = manager.set_cancel(token.clone());
    let call = checked_read("pending", name, input)?;
    let mut produced = Produced::default();
    let limit = if cancel {
        Duration::from_secs(6)
    } else {
        Duration::from_millis(250)
    };
    let run = manager.execute_approved(&mut produced, &call, limit, None, None, approved);
    tokio::pin!(run);
    tokio::select! {
        result = &mut run => panic!("{name} stopped before the write: {result:?}"),
        event = started.recv() => event.unwrap(),
    }
    if cancel {
        token.cancel();
        assert!(
            tokio::time::timeout(Duration::from_millis(40), &mut run)
                .await
                .is_err()
        );
        release.send(())?;
        run.await?;
    } else {
        let error = run.await.unwrap_err();
        assert!(error.to_string().contains("timed out"), "{error}");
    }
    let state = || (fs::read(&a).ok(), fs::read(&b).ok());
    let reported = state();
    if !cancel {
        release.send(())?;
    }
    let _settled = tokio::time::timeout(Duration::from_secs(5), turns.write()).await?;
    if !cancel {
        assert_eq!(reported, (Some(b"original\nkeep\n".to_vec()), None));
    } else {
        let expected = match name {
            "rename_file" => (None, Some(b"original\nkeep\n".to_vec())),
            "write_file" => (
                Some(b"original\nkeep\n".to_vec()),
                Some(b"approved".to_vec()),
            ),
            "edit_file" => (Some(b"approved\nkeep\n".to_vec()), None),
            _ => (Some(b"approved".to_vec()), None),
        };
        assert_eq!(reported, expected, "{name}");
    }
    Ok(reported == state())
}

#[tokio::test]
async fn timed_out_writes_never_land_after_the_result() -> Result<()> {
    let mut late = Vec::new();
    for (name, input) in cases() {
        if !held_write(name, input, false).await? {
            late.push(name);
        }
    }
    assert!(late.is_empty(), "writes after timeout: {late:?}");
    Ok(())
}

#[tokio::test]
async fn cancelled_writes_settle_before_the_result() -> Result<()> {
    for (name, input) in cases() {
        assert!(held_write(name, input, true).await?, "{name}");
    }
    Ok(())
}

#[tokio::test]
async fn final_recheck_refuses_changes_after_dispatch() -> Result<()> {
    let mut missed = Vec::new();
    for (name, input) in cases() {
        let dir = TempDir::new()?;
        let a = dir.path().join("a.rs");
        let b = dir.path().join("b.rs");
        fs::write(&a, "original\nkeep\n")?;
        let mut op = ToolOperator::new(dir.path().into());
        let approved = op.approval_files(name, &input)?;
        let changed = if name == "write_file" {
            b.clone()
        } else {
            a.clone()
        };
        op.before_persist = Some(Arc::new(move || {
            fs::write(&changed, "external").unwrap();
        }));
        let manager = ConversationManager::new(
            ApiClient::new_mock(Arc::new(MockApiClient::new(vec![]))),
            op,
        );
        let call = checked_read("changed", name, input)?;
        let result = manager
            .execute_approved(
                &mut Produced::default(),
                &call,
                Duration::from_secs(5),
                None,
                None,
                approved,
            )
            .await;
        let rejected =
            result.is_err_and(|e| e.to_string().contains("File changed during approval"));
        let intact = if name == "write_file" {
            fs::read_to_string(&a).as_deref().ok() == Some("original\nkeep\n")
                && fs::read_to_string(&b).as_deref().ok() == Some("external")
        } else {
            fs::read_to_string(&a).as_deref().ok() == Some("external") && !b.exists()
        };
        if !rejected || !intact {
            missed.push(name);
        }
    }
    assert!(
        missed.is_empty(),
        "missed a change before writing: {missed:?}"
    );
    Ok(())
}

mod started;
