use crate::runtime::DefaultCommandRunner;

#[tokio::test]
async fn plan_12_cleanup_validation_waits_for_stop_before_the_next_check() {
    use crate::runtime::validation::{ValidationCommand, ValidationStop, ValidationSuite};
    let temp = tempfile::tempdir().unwrap();
    let check = |script: &str, timeout_secs| ValidationCommand {
        label: "check".into(),
        program: "sh".into(),
        args: vec!["-c".into(), script.into()],
        timeout_secs,
    };
    let suite = ValidationSuite {
        commands: vec![
            check(
                "trap 'sleep 1; echo finished > marker; exit 0' TERM; while :; do sleep 1; done",
                1,
            ),
            check("test -s marker", 5),
        ],
    };
    let result = suite
        .run_in_dir(&DefaultCommandRunner::new(), Some(temp.path()))
        .await
        .unwrap();
    assert_eq!(
        result.outputs[0].stop_reason,
        Some(ValidationStop::Timeout { seconds: 1 })
    );
    assert_eq!(
        result.outputs[1].exit_code, 0,
        "the next check ran before the first finished its cleanup"
    );
    assert!(!result.passed);
}
