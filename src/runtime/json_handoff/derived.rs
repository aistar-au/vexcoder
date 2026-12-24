use super::RuntimeSignal;
use crate::api::client::tool_capability;
use crate::state::ToolApprovalRequest;

pub fn approval_request_signal(request: &ToolApprovalRequest) -> RuntimeSignal {
    let capability = tool_capability(&request.tool_name).map_or("unknown", |known| known.label());
    RuntimeSignal::ApprovalRequest {
        capability: capability.to_string(),
        scope: "once".to_string(),
        tool_name: Some(request.tool_name.clone()),
    }
}

pub(super) fn empty_json_object() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}
