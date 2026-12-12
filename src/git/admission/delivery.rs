use super::*;
use crate::state::ToolApprovalRequest;
use tokio::sync::oneshot;

impl ToolApprovalRequest {
    pub(crate) const REPOSITORY: &'static str = "repository_preflight";

    pub(crate) fn repository_preflight(scope: &Scope) -> Result<(Self, oneshot::Receiver<bool>)> {
        if scope.host != HOST {
            return Err(Failure::Host);
        }
        if !identifier(&scope.task) {
            return Err(Failure::Denied);
        }
        if !identifier(&scope.account)
            || scope.account.len() > 39
            || scope.account.contains(['.', '_'])
        {
            return Err(Failure::Account);
        }
        if !scope
            .repository
            .split_once('/')
            .is_some_and(|(owner, repo)| identifier(owner) && identifier(repo))
        {
            return Err(Failure::Repository);
        }
        let (response_tx, decision) = oneshot::channel();
        let request = ToolApprovalRequest {
            tool_name: Self::REPOSITORY.into(),
            input_preview: serde_json::to_string(scope).map_err(|_| Failure::Denied)?,
            response_tx,
        };
        Ok((request, decision))
    }
}

impl crate::tools::ToolOperator {
    /// Operator preflight only. No registered tool or task mutation is granted.
    pub async fn verify_repository(
        &self,
        scope: &Scope,
        policy: &dyn crate::runtime::ApprovalPolicy,
        updates: &tokio::sync::mpsc::UnboundedSender<crate::state::ConversationStreamUpdate>,
        cancel: impl Future<Output = ()>,
    ) -> Result<()> {
        use crate::runtime::{Capability, PolicyAction};
        if policy.evaluate(Capability::Network) == PolicyAction::Deny
            || (matches!(scope.operation, Operation::McpHandshake { .. })
                && policy.evaluate(Capability::McpTool) == PolicyAction::Deny)
        {
            return Err(Failure::Denied);
        }
        let (request, decision) = ToolApprovalRequest::repository_preflight(scope)?;
        let binding = scope.clone();
        tokio::select! {
            biased;
            _ = cancel => Err(Failure::Cancelled),
            result = async {
                updates.send(crate::state::ConversationStreamUpdate::ToolApprovalRequest(request))
                    .map_err(|_| Failure::Denied)?;
                verify(self.working_dir(), scope, Some((binding, decision)), policy, std::future::pending()).await
            } => result,
        }
    }
}
