use crate::runtime::backend::{ModelBackendKind, ModelProtocol, ToolCallMode};

pub(super) fn local_stream_test_config(
    url: String,
    protocol: ModelProtocol,
) -> crate::config::Config {
    let mut config = crate::config::Config::default_for_tui();
    config.model_name = "local/test-model".to_string();
    config.model_url = url;
    config.model_token = None;
    config.model_backend = ModelBackendKind::LocalRuntime;
    config.model_protocol = protocol;
    config.tool_call_mode = ToolCallMode::Structured;
    config
}
