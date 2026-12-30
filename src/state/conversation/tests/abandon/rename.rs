use super::*;
use crate::state::conversation::prompt_log::RewriteCause;

#[test]
fn rename_cut_keeps_the_record_and_repeat_count() {
    let mut manager = manager_in_pulse();
    manager.push_user_message("question".into(), None);
    for id in ["one", "two"] {
        round(&mut manager, id, "edit_file", "same", "refused");
        let entries = &mut manager
            .task_doc
            .as_mut()
            .unwrap()
            .active_pulse
            .as_mut()
            .unwrap()
            .entries;
        let Some(PulseEntry::ToolResult { is_error, .. }) = entries.last_mut() else {
            panic!()
        };
        *is_error = true;
        manager.api_messages.push(ApiMessage {
            role: "assistant".into(),
            content: Content::Blocks(vec![ContentBlock::ToolUse {
                id: id.into(),
                name: "edit_file".into(),
                input: json!({"value":"same"}),
                metadata: None,
            }]),
            cache_hint: None,
        });
        manager.api_messages.push(ApiMessage {
            role: "user".into(),
            content: Content::Blocks(vec![ContentBlock::ToolResult {
                tool_use_id: id.into(),
                content: "refused".into(),
                is_error: true,
            }]),
            cache_hint: None,
        });
        manager
            .ledger
            .refused_renames
            .insert(id.into(), "Rename a to b\n1: a".into());
        assert_eq!(manager.admit_request(0, 0).unwrap().cut, Some((3, 1)));
        let changes = manager.rewrites_before_sending();
        assert_eq!(changes[0].cause, RewriteCause::RefusedRename);
        assert_eq!(changes[0].calls, [id]);
        let entries = &manager
            .task_doc
            .as_ref()
            .unwrap()
            .active_pulse
            .as_ref()
            .unwrap()
            .entries;
        assert!(
            entries
                .iter()
                .any(|e| matches!(e,PulseEntry::ToolCall{id:call,..} if call==id))
        );
        assert!(entries.iter().any(|e|matches!(e,PulseEntry::ToolResult{tool_call_id,is_error:true,..} if tool_call_id==id)));
        assert_eq!(manager.round_made_progress(), id == "one");
    }
}
