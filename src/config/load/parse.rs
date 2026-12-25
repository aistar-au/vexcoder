use anyhow::Result;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use crate::api::client::tool_capability;
use crate::config::ApiTransport;
use crate::runtime::{ModelBackendKind, ModelProtocol, SandboxKind, ToolCallMode, ToolSet};

pub(crate) fn parse_model_backend(value: String) -> Option<ModelBackendKind> {
    match value.trim().to_ascii_lowercase().as_str() {
        "local-runtime" => Some(ModelBackendKind::LocalRuntime),
        "api-server" => Some(ModelBackendKind::ApiServer),
        _ => None,
    }
}

pub(crate) fn parse_model_protocol(value: String) -> Option<ModelProtocol> {
    match value.trim().to_ascii_lowercase().as_str() {
        "messages-v1" => Some(ModelProtocol::MessagesV1),
        "chat-compat" => Some(ModelProtocol::ChatCompat),
        _ => None,
    }
}

pub(crate) fn parse_tool_call_mode(value: String) -> Option<ToolCallMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "structured" => Some(ToolCallMode::Structured),
        _ => None,
    }
}

/// `full` or `targeted`, with the names of more built-in tools: `targeted,git_diff`.
pub(crate) fn parse_tool_set(value: &str) -> anyhow::Result<ToolSet> {
    let mut words = value.split(',').map(str::trim);
    let (first, more) = (words.next(), words.collect::<Vec<_>>());
    let unknown = |name: &&&str| tool_capability(name).is_none();
    match (first, more.iter().find(unknown)) {
        (Some("full"), None) if more.is_empty() => Ok(ToolSet::Full),
        (Some("full"), None) => Ok(ToolSet::FullWith(
            more.iter().map(ToString::to_string).collect(),
        )),
        (Some("targeted"), None) => Ok(ToolSet::Targeted(
            more.iter().map(ToString::to_string).collect(),
        )),
        _ => anyhow::bail!(
            "Invalid tools (VEX_TOOLS) '{value}': expected full or targeted, with names of tools, as in targeted,git_diff"
        ),
    }
}

pub(crate) fn parse_api_transport(value: String) -> Option<ApiTransport> {
    match value.trim().to_ascii_lowercase().as_str() {
        "http" => Some(ApiTransport::Http),
        "unix" => Some(ApiTransport::Unix),
        "both" => Some(ApiTransport::Both),
        _ => None,
    }
}

pub(crate) fn parse_sandbox_kind(value: String) -> Option<SandboxKind> {
    match value.trim().to_ascii_lowercase().as_str() {
        "passthrough" => Some(SandboxKind::Passthrough),
        "macos-exec" => Some(SandboxKind::MacosExec),
        "container" => Some(SandboxKind::Container),

        "bubblewrap" => Some(SandboxKind::Bubblewrap),
        _ => None,
    }
}

pub(crate) fn infer_model_protocol(_api_url: &str) -> ModelProtocol {
    ModelProtocol::MessagesV1
}

pub(crate) fn parse_model_headers_json() -> Result<HeaderMap> {
    let raw = match std::env::var("VEX_MODEL_HEADERS_JSON") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return Ok(HeaderMap::new()),
    };
    let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&raw)
        .map_err(|e| anyhow::anyhow!("VEX_MODEL_HEADERS_JSON is not a valid JSON object: {e}"))?;
    let mut headers = HeaderMap::new();
    for (k, v) in &map {
        let name = HeaderName::from_bytes(k.as_bytes()).map_err(|e| {
            anyhow::anyhow!("VEX_MODEL_HEADERS_JSON invalid header name {k:?}: {e}")
        })?;
        let val_str = v.as_str().ok_or_else(|| {
            anyhow::anyhow!("VEX_MODEL_HEADERS_JSON value for {k:?} must be a string")
        })?;
        let value = HeaderValue::from_str(val_str).map_err(|e| {
            anyhow::anyhow!("VEX_MODEL_HEADERS_JSON invalid header value for {k:?}: {e}")
        })?;
        headers.insert(name, value);
    }
    Ok(headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_set_is_read_or_refused_and_never_guessed() {
        let targeted =
            |more: &[&str]| ToolSet::Targeted(more.iter().map(|name| name.to_string()).collect());
        assert_eq!(parse_tool_set("full").unwrap(), ToolSet::Full);
        assert_eq!(parse_tool_set("targeted").unwrap(), targeted(&[]));
        let more = parse_tool_set("targeted, git_diff,codebase_search").unwrap();
        assert_eq!(more, targeted(&["git_diff", "codebase_search"]));
        let with = ToolSet::FullWith(vec!["compare_records".into()]);
        assert_eq!(parse_tool_set("full,compare_records").unwrap(), with);
        for wrong in ["", "small", "full,git_dif", "targeted,git_dif", "targeted,"] {
            assert!(parse_tool_set(wrong).is_err(), "{wrong}");
        }
    }
}
