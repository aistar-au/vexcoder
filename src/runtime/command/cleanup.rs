use super::*;
use tokio::{
    sync::mpsc,
    time::{Duration, timeout},
};

fn many_lines() -> CommandRequest {
    #[cfg(windows)]
    let (program, args) = (
        "cmd",
        vec!["/D", "/C", "for /L %i in (1,1,5000) do @echo record-%i"],
    );
    #[cfg(not(windows))]
    let (program, args) = (
        "sh",
        vec![
            "-c",
            "i=1; while [ $i -le 5000 ]; do echo record-$i; i=$((i+1)); done",
        ],
    );
    CommandRequest {
        program: program.into(),
        args: args.into_iter().map(str::to_owned).collect(),
        working_dir: None,
    }
}

#[tokio::test]
async fn plan_12_cleanup_full_display_keeps_the_output_tail() {
    let runner = DefaultCommandRunner::new();
    let (tx, _rx) = mpsc::channel(1);
    let handle = runner.run_streaming(many_lines(), tx).await.unwrap();
    let result = timeout(Duration::from_secs(5), handle.wait())
        .await
        .expect("a full display must allow the pipes to drain")
        .unwrap();
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.trim_end().ends_with("record-5000"));
    assert!(!result.stdout.contains("record-1\n"));
    let single = runner.run_one_shot(many_lines()).await.unwrap();
    assert_eq!(result.stdout, single.stdout);
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_decodes_after_a_split_and_drains_both_pipes() {
    let req=CommandRequest{program:"sh".into(),args:vec!["-c".into(),r#"printf '\342'; printf 'err\377or' >&2; sleep 0.05; printf '\202\254'; printf 'tail' >&2"#.into()],working_dir:None};
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    let handle = DefaultCommandRunner::new()
        .run_streaming(req, tx)
        .await
        .unwrap();
    let result = handle.wait().await.unwrap();
    assert_eq!(result.stdout, "€");
    assert_eq!(result.stderr, "err�ortail");
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_reports_incomplete_output_after_exit() {
    let request = CommandRequest {
        program: "sh".into(),
        args: vec!["-c".into(), "sleep 12 & echo ready; exit 0".into()],
        working_dir: None,
    };
    let (tx, mut rx) = mpsc::channel(4);
    let handle = DefaultCommandRunner::new()
        .run_streaming(request, tx)
        .await
        .unwrap();
    let pid = handle.pid();
    assert_eq!(rx.recv().await.unwrap().text.trim(), "ready");
    let outcome = timeout(Duration::from_secs(8), handle.wait()).await;
    kill_process_group(pid);
    let error = outcome
        .expect("a held pipe must close after five seconds")
        .err()
        .expect("incomplete output");
    assert!(
        error.to_string().contains("output is incomplete"),
        "{error}"
    );
    assert!(rx.recv().await.is_none());
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_command_can_finish_on_stop() {
    let request = CommandRequest {
        program: "sh".into(),
        args: vec![
            "-c".into(),
            "trap 'echo saved; exit 23' TERM; echo ready; while :; do :; done".into(),
        ],
        working_dir: None,
    };
    let (tx, mut rx) = mpsc::channel(2);
    let mut handle = DefaultCommandRunner::new()
        .run_streaming(request, tx)
        .await
        .unwrap();
    assert_eq!(rx.recv().await.unwrap().text.trim(), "ready");
    handle.cancel().unwrap();
    let result = timeout(Duration::from_secs(7), handle.wait())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.exit_code, 23);
    assert!(result.stdout.ends_with("saved\n"));
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_group_stop_has_a_five_second_limit() {
    let request = CommandRequest {
        program: "sh".into(),
        args: vec!["-c".into(), "trap '' TERM; echo ready; sleep 30".into()],
        working_dir: None,
    };
    let (tx, mut rx) = mpsc::channel(2);
    let mut handle = DefaultCommandRunner::new()
        .run_streaming(request, tx)
        .await
        .unwrap();
    assert_eq!(rx.recv().await.unwrap().text.trim(), "ready");
    let start = tokio::time::Instant::now();
    handle.cancel().unwrap();
    let result = timeout(Duration::from_secs(8), handle.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(start.elapsed() >= Duration::from_secs(5));
    assert_ne!(result.exit_code, 0);
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_group_survives_its_leader_until_force() {
    let request = CommandRequest {
        program: "sh".into(),
        args: vec![
            "-c".into(),
            "trap 'exit 0' TERM; (trap '' TERM; echo ready; exec sleep 30) & wait".into(),
        ],
        working_dir: None,
    };
    let (tx, mut rx) = mpsc::channel(2);
    let mut handle = DefaultCommandRunner::new()
        .run_streaming(request, tx)
        .await
        .unwrap();
    let pid = handle.pid();
    assert_eq!(rx.recv().await.unwrap().text.trim(), "ready");
    handle.cancel().unwrap();
    let outcome = timeout(Duration::from_secs(9), handle.wait()).await;
    if !matches!(outcome, Ok(Ok(_))) {
        kill_process_group(pid);
    }
    outcome
        .expect("group shutdown exceeded the deadline")
        .expect("group member retained its pipe");
}

#[cfg(unix)]
#[tokio::test]
async fn plan_12_cleanup_stops_a_pipe_holder_before_reporting_incomplete_output() {
    let cwd = tempfile::tempdir().unwrap();
    let req = CommandRequest {
        program: "sh".into(),
        args: vec![
            "-c".into(),
            "(sleep 6; printf late > late) & echo ready".into(),
        ],
        working_dir: Some(cwd.path().to_owned()),
    };
    let result = timeout(
        Duration::from_secs(8),
        DefaultCommandRunner::new().run_one_shot(req),
    )
    .await
    .expect("the output deadline must be bounded");
    assert!(
        result
            .err()
            .unwrap()
            .to_string()
            .contains("output is incomplete")
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        !cwd.path().join("late").exists(),
        "a process wrote after the command ended"
    );
}

#[tokio::test]
async fn plan_12_cleanup_preview_preserves_split_text_after_invalid_bytes() {
    let mut input = vec![b'a'; 8192];
    input[0] = 0xff;
    input[8191] = 0xe2;
    input.extend_from_slice(&[0x82, 0xac, 0xe2]);
    let (tx, mut rx) = mpsc::channel(4);
    let (captured, total) = drain(input.as_slice(), Some(tx), StreamKind::Stderr, input.len())
        .await
        .unwrap();
    let mut displayed = String::new();
    while let Some(chunk) = rx.recv().await {
        assert!(matches!(chunk.stream, StreamKind::Stderr));
        displayed.push_str(&chunk.text);
    }
    assert_eq!(total, input.len());
    assert!(captured.starts_with('�'));
    assert!(captured.ends_with("€�"));
    assert!(
        displayed == captured,
        "preview ended with {:?}",
        displayed.chars().rev().take(4).collect::<Vec<_>>()
    );
}
