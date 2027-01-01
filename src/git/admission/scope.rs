use super::*;
use crate::{
    config::McpTransport,
    mcp::McpRegistry,
    runtime::{ApprovalPolicy, Capability, PolicyAction, RuntimeSignal, timestamp::UtcTimestamp},
    state::ToolStatus,
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    RepositoryRead,
    McpHandshake {
        server: PathBuf,
        transport: McpTransport,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Scope {
    pub task: String,
    pub host: String,
    pub account: String,
    pub repository: String,
    pub operation: Operation,
}

pub(super) struct Approval(pub(super) Scope);

pub(super) struct Binding {
    scope: Scope,
    policy: PolicyAction,
    answer: tokio::sync::oneshot::Receiver<bool>,
}

impl Binding {
    pub(super) async fn request(
        scope: &Scope,
        policy: &dyn ApprovalPolicy,
        updates: &crate::runtime::inbox::Sender,
    ) -> Result<Self> {
        use crate::state::ToolApprovalRequest;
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
        // A credentialed handshake also needs the approved executable identity.
        if scope.operation != Operation::RepositoryRead {
            return Err(Failure::Transport);
        }
        let policy = policy.evaluate(Capability::Network);
        if policy == PolicyAction::Deny {
            return Err(Failure::Denied);
        }
        let (response_tx, answer) = tokio::sync::oneshot::channel();
        let request = ToolApprovalRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            call_id: None,
            tool_name: ToolApprovalRequest::REPOSITORY.into(),
            input_preview: serde_json::to_string(scope).map_err(|_| Failure::Denied)?,
            review: None,
            response_tx,
        };
        updates
            .publish(crate::runtime::UiUpdate::ToolApprovalRequest(request))
            .await;
        Ok(Self {
            scope: scope.clone(),
            policy,
            answer,
        })
    }

    pub(super) async fn redeem(
        self,
        scope: &Scope,
        policy: &dyn ApprovalPolicy,
    ) -> Result<Approval> {
        if self.answer.await != Ok(true)
            || self.scope != *scope
            || self.policy != policy.evaluate(Capability::Network)
        {
            return Err(Failure::Denied);
        }
        Ok(Approval(self.scope))
    }
}

impl crate::tools::ToolOperator {
    /// Ask the operator to verify one repository read. The approval covers
    /// this check alone. A closed controller or a changed scope declines it.
    pub async fn verify_repository(
        &self,
        scope: &Scope,
        policy: &dyn ApprovalPolicy,
        updates: &crate::runtime::inbox::Sender,
        cancel: impl Future<Output = ()>,
    ) -> Result<()> {
        tokio::pin!(cancel);
        let approval = tokio::select! {
            biased;
            _ = &mut cancel => return Err(Failure::Cancelled),
            result = async {
                Binding::request(scope, policy, updates).await?.redeem(scope, policy).await
            } => result?,
        };
        verify(self.working_dir(), scope, Some(approval), policy, cancel).await
    }
}

impl Failure {
    pub fn signal(self, tool_call_id: String) -> RuntimeSignal {
        RuntimeSignal::ToolCallFailed {
            evidence: None,
            tool_call_id,
            tool_name: Some(crate::state::ToolApprovalRequest::REPOSITORY.into()),
            status: ToolStatus::Error,
            started_at: None,
            completed_at: UtcTimestamp::now().wire_millis(),
            duration_ms: None,
            output: self.to_string(),
        }
    }
}

/// Operator preflight only. This never authorizes a task mutation or registers a tool.
pub(super) async fn verify(
    cwd: &Path,
    scope: &Scope,
    approval: Option<Approval>,
    policy: &dyn ApprovalPolicy,
    cancel: impl Future<Output = ()>,
) -> Result<()> {
    let tools = Tools::local();
    tokio::select! {
        biased;
        _ = cancel => Err(Failure::Cancelled),
        result = tools.check(cwd, scope, approval, policy) => result,
    }
}

impl Tools {
    pub(super) async fn check(
        &self,
        cwd: &Path,
        scope: &Scope,
        approval: Option<Approval>,
        policy: &dyn ApprovalPolicy,
    ) -> Result<()> {
        if scope.host != HOST {
            return Err(Failure::Host);
        }
        self.host()?;
        if scope.task.trim().is_empty()
            || approval.as_ref().map(|a| &a.0) != Some(scope)
            || policy.evaluate(Capability::Network) == PolicyAction::Deny
        {
            return Err(Failure::Denied);
        }
        let (owner, repo) = scope
            .repository
            .split_once('/')
            .ok_or(Failure::Repository)?;
        if !identifier(owner) || !identifier(repo) {
            return Err(Failure::Repository);
        }
        let server = match &scope.operation {
            Operation::RepositoryRead => None,
            Operation::McpHandshake { server, transport } => {
                if policy.evaluate(Capability::McpTool) == PolicyAction::Deny {
                    return Err(Failure::Denied);
                }
                if *transport != McpTransport::Stdio
                    || !server.is_absolute()
                    || server.file_name()
                        != Some(std::ffi::OsStr::new(if cfg!(windows) {
                            "github-mcp-server.exe"
                        } else {
                            "github-mcp-server"
                        }))
                    || dunce::canonicalize(server).as_ref().ok() != Some(server)
                {
                    return Err(Failure::Transport);
                }
                Some(server)
            }
        };
        if self.git.is_none() {
            return Err(Failure::Git);
        }
        let token = if server.is_some() {
            Some(self.token(cwd).await?)
        } else {
            None
        };
        if self.identity(cwd, token.as_ref()).await? != scope.account {
            return Err(Failure::Account);
        }
        let endpoint = format!("repos/{}", scope.repository);
        let mut cmd = self.command(
            cwd,
            &[
                "api",
                "--hostname",
                HOST,
                &endpoint,
                "--jq",
                "select(.permissions.pull == true) | .full_name",
            ],
        )?;
        if let Some(secret) = &token {
            cmd.env("GH_TOKEN", &secret.0).env_remove("GITHUB_TOKEN");
        }
        if probe(cmd, Failure::Repository).await?.trim() != scope.repository {
            return Err(Failure::Repository);
        }
        if let (Some(path), Some(secret)) = (server, token) {
            McpRegistry::probe_stdio(path, &secret.0)
                .await
                .map_err(|_| Failure::Transport)?;
        }
        Ok(())
    }
}
