use super::*;
use crate::api::ApiClient;
use crate::mcp::{McpRegistry, McpRegistryRollup};
use crate::runtime::frontend::FrontendAdapter;
use crate::runtime::project_instructions::{InstructionSource, load_instructions_for_workspace};
use crate::runtime::{ConfiguredSandbox, resolve_configured_sandbox};

#[derive(Clone, Debug, Default)]
pub struct FacadeBootstrap {
    pub instructions_path: Option<String>,
    /// Inclusion manifest from the session-start load. `/context` renders this
    /// snapshot so it matches the text already placed on `ApiClient`.
    pub instruction_manifest: Vec<InstructionSource>,
    pub notes_warning: Option<String>,
    pub sandbox: ConfiguredSandbox,
    pub sandbox_warning: Option<String>,
    pub mcp_rollup: Option<McpRegistryRollup>,
}

pub fn build_facade_client(config: &Config) -> AppResult<(ApiClient, FacadeBootstrap)> {
    let set = load_instructions_for_workspace(
        &config.working_dir,
        config.max_project_instructions_tokens,
    );
    set.emit_skip_warnings(config.max_project_instructions_tokens);
    let instructions_text = set.included_content();
    let instructions_path = set.display_path();
    let instruction_manifest = set.manifest;

    let (client, notes_warning) = build_api_client_with_notes(config)?;
    Ok((
        client.with_project_instructions(instructions_text),
        FacadeBootstrap {
            instructions_path,
            instruction_manifest,
            notes_warning,
            sandbox: ConfiguredSandbox::default(),
            sandbox_warning: None,
            mcp_rollup: None,
        },
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExecutionProfile {
    Interactive,
    Api,
    Batch,
}

pub(crate) fn build_task_context(
    config: &Config,
    profile: ExecutionProfile,
) -> AppResult<(
    RuntimeContext,
    crate::runtime::inbox::Receiver,
    FacadeBootstrap,
)> {
    let batch = profile == ExecutionProfile::Batch;
    if batch
        && config
            .http_hooks
            .iter()
            .any(|h| h.on_fail == crate::config::HookOnFail::Abort)
    {
        return Err(anyhow::anyhow!(
            "A mandatory HTTP hook requires an interactive or served session."
        )
        .into());
    }
    let (sandbox, sandbox_warning) = resolve_configured_sandbox(&config.sandbox)?;
    let sandbox = sandbox.bind(&config.working_dir);
    crate::state::warm_codebase_index_with_config(&config.working_dir, &config.search);
    let mcp_registry = McpRegistry::connect_all_blocking(&config.mcp_servers)?;
    let mcp_rollup = mcp_registry.as_ref().map(|registry| registry.rollup());
    let (client, mut bootstrap) = build_facade_client(config)?;
    let client = client.with_extra_tool_definitions(
        mcp_registry
            .as_ref()
            .map(|registry| registry.tool_definitions())
            .unwrap_or_default(),
    );
    bootstrap.sandbox = sandbox.clone();
    bootstrap.sandbox_warning = sandbox_warning;
    bootstrap.mcp_rollup = mcp_rollup;
    let operator = ToolOperator::new(config.working_dir.clone());
    let conversation = ConversationManager::new_with_hooks_full(
        client,
        operator,
        config.hooks.clone(),
        if batch {
            Vec::new()
        } else {
            config.http_hooks.clone()
        },
    )
    .with_search_config(config.search.clone())
    .with_sandbox(sandbox)
    .with_mcp_registry(mcp_registry)
    .with_compaction_config(config.compaction.clone())
    .with_undo_enabled(!batch && config.undo.enabled)
    .with_max_undo_checkpoints(config.undo.max_checkpoints);
    let (update_tx, update_rx) = crate::runtime::inbox::channel();
    let ctx = RuntimeContext::new(conversation, update_tx, CancellationToken::new());
    Ok((ctx, update_rx, bootstrap))
}

pub fn build_facade_runtime<M: RuntimeMode>(
    config: &Config,
    mode: M,
) -> AppResult<(Runtime<M>, RuntimeContext, FacadeBootstrap)> {
    let (ctx, rx, bootstrap) = build_task_context(config, ExecutionProfile::Interactive)?;
    Ok((Runtime::new(mode, rx), ctx, bootstrap))
}

pub async fn execute_facade_runtime<M, F>(
    config: &Config,
    mode: M,
    frontend: &mut F,
) -> AppResult<FacadeBootstrap>
where
    M: RuntimeMode,
    F: FrontendAdapter<M>,
{
    let (mut ctx, rx, bootstrap) = build_task_context(config, ExecutionProfile::Api)?;
    let mut runtime = Runtime::new(mode, rx);
    runtime.run(frontend, &mut ctx).await;
    ctx.shutdown_resources().await;
    Ok(bootstrap)
}

pub async fn run_tui_session<F>(
    config: Config,
    resume_state: Option<TaskState>,
    frontend: &mut F,
) -> AppResult<()>
where
    F: FrontendAdapter<TuiMode>,
{
    let (mut runtime, mut ctx) = match resume_state {
        Some(state) => build_runtime_with_resume(config, state)?,
        None => build_runtime(config)?,
    };
    ctx.populate_local_server_info().await;
    runtime.run(frontend, &mut ctx).await;
    ctx.shutdown_resources().await;
    Ok(())
}
