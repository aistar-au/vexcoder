use std::process::ExitCode;
use vexcoder::exec::exit_code_for_status;
use vexcoder::runtime::TaskStatus;

#[test]
fn completed_exec_is_success_and_every_other_task_state_fails() {
    assert_eq!(
        exit_code_for_status(TaskStatus::Completed),
        ExitCode::SUCCESS
    );
    for status in [
        TaskStatus::Ready,
        TaskStatus::Running,
        TaskStatus::AwaitingApproval,
        TaskStatus::Cancelling,
        TaskStatus::Failed,
        TaskStatus::Cancelled,
        TaskStatus::MaxTurnsReached,
    ] {
        assert_eq!(
            exit_code_for_status(status.clone()),
            ExitCode::FAILURE,
            "{status:?}"
        );
    }
}

#[test]
fn exec_distinguishes_success_unverified_and_failure() {
    assert_eq!(
        exit_code_for_status(TaskStatus::Completed),
        ExitCode::SUCCESS
    );
    assert_eq!(
        exit_code_for_status(TaskStatus::FinishedUnverified),
        ExitCode::from(3)
    );
    for status in [
        TaskStatus::Ready,
        TaskStatus::Running,
        TaskStatus::AwaitingApproval,
        TaskStatus::Cancelling,
        TaskStatus::Failed,
        TaskStatus::Cancelled,
        TaskStatus::MaxTurnsReached,
    ] {
        assert_eq!(
            exit_code_for_status(status.clone()),
            ExitCode::FAILURE,
            "{status:?}"
        );
    }
}

#[test]
fn task_status_survives_resume() {
    use vexcoder::runtime::TaskState;
    let dir = tempfile::tempdir().unwrap();
    let mut state = TaskState::new("restore".into());
    for status in [
        TaskStatus::Completed,
        TaskStatus::Failed,
        TaskStatus::FinishedUnverified,
    ] {
        state.status = status.clone();
        state.save(dir.path()).unwrap();
        let restored = TaskState::load(dir.path(), "restore").unwrap();
        assert_eq!(restored.status, status);
        assert_eq!(
            exit_code_for_status(restored.status),
            exit_code_for_status(status)
        );
    }
}
