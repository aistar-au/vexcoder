//! One approval belongs to a single checked call in the active pulse.
use super::{CheckedCall, ConversationManager, PulseToolPolicy, tool_approval_enabled};
use crate::api::ApiClient;
use crate::tools::operator::git_review::GitReview;
use std::sync::Arc;

/// The checked call stays immutable across the decision. Its exact name also
/// determines the wire capability. Replacing the client changes the policy
/// generation, even when the replacement advertises the same tools.
pub(in crate::state::conversation) struct Grant<'a> {
    call: &'a CheckedCall,
    client: Arc<ApiClient>,
    confirmation: bool,
    pulse: Option<(String, usize, PulseToolPolicy)>,
    /// What the prompt showed for a Git call. It goes to the tool when the grant is redeemed.
    pub(super) review: Option<Arc<GitReview>>,
}

fn pulse(task: &ConversationManager) -> Option<(String, usize, PulseToolPolicy)> {
    let doc = task.task_doc()?;
    let active = doc.active_pulse.as_ref()?;
    Some((doc.info.id.clone(), active.turn_index, active.tool_policy))
}

impl<'a> Grant<'a> {
    pub(in crate::state::conversation) fn new(
        task: &ConversationManager,
        call: &'a CheckedCall,
    ) -> Self {
        Self {
            call,
            client: Arc::clone(&task.client),
            confirmation: tool_approval_enabled(task.client.is_local_endpoint()),
            pulse: pulse(task),
            review: None,
        }
    }

    pub(in crate::state::conversation) fn redeem(
        self,
        task: &ConversationManager,
        call: &CheckedCall,
    ) -> bool {
        !task.cancel.is_cancelled()
            && self.pulse.is_some()
            && self.pulse == pulse(task)
            && Arc::ptr_eq(&self.client, &task.client)
            && self.confirmation == tool_approval_enabled(task.client.is_local_endpoint())
            && self.call.id() == call.id()
            && self.call.name() == call.name()
            && self.call.input() == call.input()
    }
}
