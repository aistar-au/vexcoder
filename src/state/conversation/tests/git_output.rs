use super::result_pages::{Session, evidence};
use super::*;
use crate::state::conversation::results::RoundResults;
use crate::test_support::git::init_repo;

pub(super) async fn run(manager: &ConversationManager, token: &str) -> Result<String> {
    manager
        .execute_tool_with_timeout_with_updates(
            "git_output",
            &json!({"cursor":token}),
            Duration::from_secs(10),
            None,
        )
        .await
}

fn offer(
    manager: &mut ConversationManager,
    native: bool,
    n: usize,
    from: Option<&str>,
    data: &str,
) -> String {
    let mut round = RoundResults::new(native, 700);
    let (name, input) = match from {
        Some(token) => ("git_output", json!({"cursor":token})),
        None => ("git_diff", json!({})),
    };
    manager.add_result(
        format!("tx_{n}_0001"),
        name,
        &input,
        &Ok(data.into()),
        None,
        &mut round,
    );
    let mut message = round.message();
    manager.round = round;
    manager.shorten_results_in(&mut message, 240);
    let page = match &message.content {
        Content::Text(text) => text
            .strip_prefix(&format!("tool_result {name}:\n"))
            .unwrap()
            .to_string(),
        Content::Blocks(blocks) => {
            let ContentBlock::ToolResult { content, .. } = &blocks[0] else {
                panic!()
            };
            content.clone()
        }
    };
    assert!(page.chars().count() <= 240);
    manager.api_messages.push(message);
    page
}

#[tokio::test]
async fn git_pages_follow_current_ids() -> Result<()> {
    for native in [true, false] {
        let tmp = TempDir::new()?;
        let root = dunce::canonicalize(tmp.path())?;
        init_repo(&root);
        let file = root.join("tracked.txt");
        std::fs::write(&file, "a中🦀\n".repeat(220))?;
        let mut manager = Session::new(&root, "page", &[]).manager;
        let diff = manager.tool_operator.git_diff(false, None)?;
        assert!(diff.contains("中🦀"));
        let started = crate::git::started(&root);
        assert!(started > 0);
        let mut page = offer(&mut manager, native, 1, None, &diff);
        std::fs::write(file, "another change")?;
        let mut bytes = String::new();
        let mut n = 1;
        loop {
            let (header, body) = page.split_once('\n').unwrap();
            assert!(
                header.starts_with(&format!(
                    "Git page tx_1_0001:{}/{} ",
                    bytes.len(),
                    diff.len()
                )),
                "{header}"
            );
            assert!(!body.is_empty());
            bytes.push_str(body);
            if header.ends_with(" END") {
                break;
            }
            let (_, token) = header.split_once("git_output cursor ").unwrap();
            assert!(token.starts_with(&format!("tx_1_0001:{}:", bytes.len())));
            if n == 1 {
                assert!(run(&manager, token).await.is_err());
            }
            manager.accept_results();
            let invalid = token.replacen(&format!(":{}:", bytes.len()), ":1:", 1);
            assert!(run(&manager, &invalid).await.is_err());
            let data = run(&manager, token).await?;
            n += 1;
            let next = offer(&mut manager, native, n, Some(token), &data);
            manager.accept_results();
            assert!(run(&manager, token).await.is_err());
            page = next;
        }
        assert!(n > 2);
        assert_eq!(bytes.as_bytes(), diff.as_bytes());
        assert_eq!(crate::git::started(&root), started);
    }
    Ok(())
}

#[tokio::test]
async fn only_a_delivered_cursor_in_its_task_can_read_retained_git_output() -> Result<()> {
    let tmp = TempDir::new()?;
    let folder = tmp.path();
    let mut manager = Session::new(folder, "original", &[]).manager;
    let diff = "中".repeat(800);
    let page = offer(&mut manager, true, 1, None, &diff);
    let token = page
        .lines()
        .next()
        .unwrap()
        .split_once("cursor ")
        .unwrap()
        .1;
    manager.accept_results();
    assert!(run(&manager, token).await.is_ok());
    let mut other = Session::new(folder, "other", &[]).manager;
    offer(&mut other, true, 1, None, &diff);
    other.accept_results();
    assert!(run(&other, token).await.is_err());
    assert!(
        run(&manager, "tx_0123456789abcdef0123456789abcdef:1")
            .await
            .is_err()
    );
    let wrong = token.replacen("tx_1_0001", "tx_0123456789abcdef0123456789abcdef", 1);
    assert!(run(&manager, &wrong).await.is_err());
    let mut parts = token.split(':');
    let wrong = format!("{}:1:{}", parts.next().unwrap(), parts.nth(1).unwrap());
    assert!(run(&manager, &wrong).await.is_err());
    let file = evidence(folder, "original").join("1");
    std::fs::write(&file, "x".repeat(diff.len()))?;
    assert!(
        run(&manager, token)
            .await
            .unwrap_err()
            .to_string()
            .contains("result_expired")
    );
    std::fs::remove_file(file)?;
    assert!(run(&manager, token).await.is_err());
    Ok(())
}
