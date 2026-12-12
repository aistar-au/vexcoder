use super::*;
use crate::{
    config::McpTransport,
    mcp::McpRegistry,
    runtime::{ApprovalPolicy, Capability, PolicyAction, RuntimeSignal, timestamp::UtcTimestamp},
    state::ToolStatus,
};

#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Operation {
    RepositoryRead,
    McpHandshake {
        server: PathBuf,
        /// SHA-256 supplied by the trusted operator independently of workspace configuration.
        sha256: [u8; 32],
        transport: McpTransport,
    },
}

#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Scope {
    pub task: String,
    pub host: String,
    pub account: String,
    pub repository: String,
    pub operation: Operation,
}

impl Scope {
    pub(super) fn check_policy(&self, policy: &dyn ApprovalPolicy) -> Result<()> {
        if policy.evaluate(Capability::Network) == PolicyAction::Deny
            || (matches!(self.operation, Operation::McpHandshake { .. })
                && policy.evaluate(Capability::McpTool) == PolicyAction::Deny)
        {
            return Err(Failure::Denied);
        }
        Ok(())
    }
}

impl Failure {
    pub fn signal(self, tool_call_id: String) -> RuntimeSignal {
        RuntimeSignal::ToolCallFailed {
            evidence: None,
            tool_call_id,
            tool_name: Some("repository_preflight".into()),
            status: ToolStatus::Error,
            started_at: None,
            completed_at: UtcTimestamp::now().wire_millis(),
            duration_ms: None,
            output: self.to_string(),
        }
    }
}

/// Operator preflight only. This never authorizes a task mutation or registers a tool.
pub(crate) async fn verify(
    cwd: &Path,
    scope: &Scope,
    approval: Option<(Scope, tokio::sync::oneshot::Receiver<bool>)>,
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
        approval: Option<(Scope, tokio::sync::oneshot::Receiver<bool>)>,
        policy: &dyn ApprovalPolicy,
    ) -> Result<()> {
        if scope.host != HOST {
            return Err(Failure::Host);
        }
        self.host()?;
        scope.check_policy(policy)?;
        if scope.task.trim().is_empty() {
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
            Operation::McpHandshake {
                server,
                transport,
                sha256,
            } => {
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
                Some((server, sha256))
            }
        };
        let (bound, decision) = approval.ok_or(Failure::Denied)?;
        if bound != *scope || decision.await != Ok(true) {
            return Err(Failure::Denied);
        }
        // Approval may arrive after an operator revokes a capability.
        scope.check_policy(policy)?;
        if self.git.is_none() {
            return Err(Failure::Git);
        }
        let token = if server.is_some() {
            let token = self.token(cwd).await?;
            scope.check_policy(policy)?;
            Some(token)
        } else {
            None
        };
        if self.identity(cwd, token.as_ref()).await? != scope.account {
            return Err(Failure::Account);
        }
        scope.check_policy(policy)?;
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
        scope.check_policy(policy)?;
        if let (Some((path, digest)), Some(secret)) = (server, token) {
            McpRegistry::probe_stdio(path, digest, &secret.0)
                .await
                .map_err(|_| Failure::Transport)?;
        }
        Ok(())
    }
}
