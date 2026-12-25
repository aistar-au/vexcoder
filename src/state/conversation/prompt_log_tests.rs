//! The start of a request stays as it is unless a named cause changed it.
use super::RewriteCause::*;
use super::*;
use crate::api::{ApiClient, mock_client::MockApiClient};
use crate::tools::ToolOperator;
use std::sync::Arc;

fn manager() -> ConversationManager {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let mut manager = ConversationManager::new(client, ToolOperator::new(std::env::temp_dir()));
    for text in ["one", "two", "three"] {
        manager.push_user_message(text.into(), None);
    }
    assert!(manager.rewrites_before_sending().is_empty());
    manager
}

fn causes(manager: &mut ConversationManager) -> Vec<RewriteCause> {
    let rewrites = manager.rewrites_before_sending();
    rewrites.iter().map(|one| one.cause).collect()
}

fn set(manager: &mut ConversationManager, at: usize) {
    manager.api_messages[at].content = Content::Text("changed".into());
}

#[test]
fn a_history_that_grows_is_no_rewrite() {
    let mut manager = manager();
    manager.push_user_message("four".into(), None);
    assert!(causes(&mut manager).is_empty());
}

#[test]
fn a_change_is_recorded_once_with_its_cause_also_when_no_message_goes() {
    let mut manager = manager();
    manager.rewrite_history(BudgetPrune, 1..2, |this| set(this, 1));
    manager.rewrite_history(BudgetPrune, 1..2, |_| ());
    let rewrites = manager.rewrites_before_sending();
    assert_eq!(rewrites.len(), 1);
    assert_eq!(
        (rewrites[0].cause, rewrites[0].messages),
        (BudgetPrune, (3, 3))
    );
    assert_ne!(rewrites[0].digests.0, rewrites[0].digests.1);
    assert!(causes(&mut manager).is_empty());
    manager.clear_messages();
    assert_eq!(causes(&mut manager), [SessionReset]);
}

#[test]
#[should_panic(expected = "Unexpected")]
fn a_change_that_nobody_declared_is_an_error() {
    let mut manager = manager();
    set(&mut manager, 0);
    manager.rewrites_before_sending();
}

/// A cause covers only the messages that it named.
#[test]
#[should_panic(expected = "Unexpected")]
fn a_cause_does_not_excuse_a_change_beside_it() {
    let mut manager = manager();
    manager.rewrite_history(Compaction, 0..2, |this| {
        this.api_messages.remove(0);
        set(this, 1);
    });
    manager.rewrites_before_sending();
}

#[test]
fn what_comes_before_the_history_has_causes_too() {
    let mut manager = manager();
    manager.set_model_name("other");
    assert_eq!(causes(&mut manager), [ModelSwitch]);
    let client = manager.client();
    client.set_supplementary_system_prompt(Some("a note".into()));
    assert_eq!(causes(&mut manager), [PromptChange]);
    manager.workspace_block(Some("a"));
    manager.workspace_block(Some("a"));
    manager.workspace_block(None);
    assert!(causes(&mut manager).is_empty());
    manager.workspace_block(Some("b"));
    assert_eq!(causes(&mut manager), [WorkspaceChange]);
}
