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
