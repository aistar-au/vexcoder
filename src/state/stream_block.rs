use serde::{Deserialize, Serialize};

#[derive(schemars::JsonSchema, Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[schemars(deny_unknown_fields)]
pub enum StreamBlock {
    Thinking {
        content: String,
        collapsed: bool,
    },

    ToolCall {
        #[schemars(extend("minLength" = 1))]
        id: String,
        #[schemars(extend("pattern" = r"^([a-z][a-z0-9_-]*|mcp\.[a-z][a-z0-9_-]*\.[a-z][a-z0-9_-]*)$"))]
        name: String,
        #[schemars(with = "std::collections::BTreeMap<String, serde_json::Value>")]
        input: serde_json::Value,
        status: ToolStatus,
    },

    ToolResult {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        evidence: Option<Box<crate::tool_evidence::Evidence>>,
        #[schemars(extend("minLength" = 1))]
        tool_call_id: String,
        output: String,
        is_error: bool,
    },

    FinalText {
        content: String,
    },
}

#[derive(schemars::JsonSchema, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Pending,
    WaitingApproval,
    Executing,
    Complete,
    Error,
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stream_block_round_trip_serialization() {
        let block = StreamBlock::Thinking {
            content: "test".to_string(),
            collapsed: false,
        };
        let json = serde_json::to_string(&block).unwrap();
        let parsed: StreamBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, block);
    }
}
