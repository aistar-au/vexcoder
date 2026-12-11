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
