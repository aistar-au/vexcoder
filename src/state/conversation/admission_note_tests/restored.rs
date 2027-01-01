use super::*;

// Linux CPU run, Chat, task-edit/1/tx_14_0001. A later cut described the
// restoration notice as another instruction from the user.
#[test]
fn restored_workspace_notice_is_not_a_user_request() {
    let notice = crate::runtime::policy::RESTORED_WORKSPACE_NOTICE;
    let notes = removed_entries(&[
        message("user", "Repair the reader."),
        message("user", notice),
    ]);
    assert_eq!(notes, ["- asked: Repair the reader."]);
}
