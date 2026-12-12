use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMessage {
    pub role: String,
    pub content: Content,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Content {
    Text(String),
    Blocks(Vec<ContentBlock>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        citations: Option<Vec<serde_json::Value>>,
    },
    ToolUse {
        id: String,
        name: String,
        #[serde(default = "default_json_object")]
        input: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<ToolUseMetadata>,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(default)]
        is_error: bool,
    },
    Thinking {
        thinking: String,
        signature: String,
    },
    ThinkingData {
        data: String,
    },
    ServerToolUse {
        id: String,
        name: String,
        #[serde(default = "default_json_object")]
        input: serde_json::Value,
    },
    WebSearchToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: serde_json::Value,
    },
}

fn default_json_object() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderAnnotation {
    pub kind: String,
    pub value: Option<serde_json::Value>,
    pub omission_reason: Option<String>,
}

#[derive(schemars::JsonSchema, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[schemars(deny_unknown_fields)]
pub struct StreamChunkMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_annotation: Option<ProviderAnnotation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logprobs: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_progress: Option<StreamPromptProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timings: Option<StreamTimings>,
}

#[derive(schemars::JsonSchema, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[schemars(deny_unknown_fields)]
pub struct StreamPromptProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_ms: Option<f64>,
}

#[derive(schemars::JsonSchema, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[schemars(deny_unknown_fields)]
pub struct StreamTimings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_per_token_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_per_second: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_per_token_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_per_second: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolUseMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice_index: Option<usize>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ServerToolUsage {
    pub web_search_requests: Option<u64>,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ApiUsage {
    #[serde(default, alias = "prompt_tokens")]
    pub input_tokens: Option<u64>,
    #[serde(default, alias = "completion_tokens")]
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub total_tokens: Option<u64>,
    #[serde(default)]
    pub cache_creation_input_tokens: Option<u64>,
    #[serde(default)]
    pub cache_read_input_tokens: Option<u64>,
    #[serde(default)]
    pub cache_creation: Option<serde_json::Value>,
    #[serde(default)]
    pub service_tier: Option<String>,
    #[serde(default)]
    pub web_search_requests: Option<u64>,
    #[serde(default)]
    pub server_tool_use: Option<ServerToolUsage>,
    #[serde(default)]
    pub inference_geo: Option<String>,
    #[serde(default)]
    pub prompt_tokens_details: Option<PromptTokenDetails>,
    #[serde(default)]
    pub completion_tokens_details: Option<CompletionTokenDetails>,
    #[serde(default)]
    pub prefix_cache: Option<PrefixCacheStats>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct PrefixCacheStats {
    #[serde(default)]
    pub cache_hit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_fingerprint: Option<String>,
}

#[derive(schemars::JsonSchema, Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[schemars(deny_unknown_fields)]
pub struct PromptTokenDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_tokens: Option<u64>,
}

#[derive(schemars::JsonSchema, Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[schemars(deny_unknown_fields)]
pub struct CompletionTokenDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_prediction_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_prediction_tokens: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crit_02_regression() {
        let msg = ApiMessage {
            role: "user".into(),
            content: Content::Text("Hello".into()),
            cache_hint: None,
        };
        let serialized = serde_json::to_value(&msg).unwrap();

        assert!(
            serialized.get("content").is_some(),
            "Missing 'content' key in JSON!"
        );
        assert!(
            serialized.get("cache_hint").is_none(),
            "cache_hint must be omitted from the wire payload when None"
        );
    }

    #[test]
    fn test_api_message_cache_hint_round_trip() {
        let msg = ApiMessage {
            role: "user".into(),
            content: Content::Text("Hello".into()),
            cache_hint: Some("fp-0123456789abcdef".into()),
        };
        let serialized = serde_json::to_value(&msg).unwrap();
        assert_eq!(serialized["cache_hint"], "fp-0123456789abcdef");
        let decoded: ApiMessage = serde_json::from_value(serialized).unwrap();
        assert_eq!(decoded.cache_hint.as_deref(), Some("fp-0123456789abcdef"));
    }

    #[test]
    fn test_api_usage_prefix_cache_deserialises() {
        let json = r#"{
            "input_tokens":200,"output_tokens":40,
            "prefix_cache":{
                "cache_hit":true,
                "cache_read_tokens":160,
                "cache_creation_tokens":0,
                "prefix_fingerprint":"fp-deadbeef"
            }
        }"#;
        let usage: ApiUsage = serde_json::from_str(json).unwrap();
        let stats = usage.prefix_cache.expect("prefix_cache must deserialise");
        assert!(stats.cache_hit);
        assert_eq!(stats.cache_read_tokens, Some(160));
        assert_eq!(stats.cache_creation_tokens, Some(0));
        assert_eq!(stats.prefix_fingerprint.as_deref(), Some("fp-deadbeef"));
    }

    #[test]
    fn test_content_block_thinking_deserialises() {
        let json = r#"{"type":"thinking","thinking":"let me think","signature":"sig123"}"#;
        let block: ContentBlock = serde_json::from_str(json).unwrap();
        match block {
            ContentBlock::Thinking {
                thinking,
                signature,
            } => {
                assert_eq!(thinking, "let me think");
                assert_eq!(signature, "sig123");
            }
            other => panic!("expected Thinking variant, got {:?}", other),
        }
    }

    #[test]
    fn test_content_block_legacy_external_thinking_tag_is_rejected() {
        let json = r#"{"type":"redacted_thinking","data":"opaque"}"#;
        assert!(serde_json::from_str::<ContentBlock>(json).is_err());
    }

    #[test]
    fn test_content_block_transitional_internal_thinking_tag_is_rejected() {
        let json = r#"{"type":"suppressed_thinking","data":"opaque"}"#;
        assert!(serde_json::from_str::<ContentBlock>(json).is_err());
    }

    #[test]
    fn test_content_block_thinking_data_serialises_to_neutral_tag() {
        let block = ContentBlock::ThinkingData {
            data: "opaque".into(),
        };
        let value = serde_json::to_value(&block).unwrap();
        assert_eq!(
            value.get("type").and_then(serde_json::Value::as_str),
            Some("thinking_data")
        );
    }

    #[test]
    fn test_content_block_thinking_data_deserialises() {
        let json = r#"{"type":"thinking_data","data":"opaque"}"#;
        let block: ContentBlock = serde_json::from_str(json).unwrap();
        assert!(matches!(block, ContentBlock::ThinkingData { .. }));
    }

    #[test]
    fn test_api_usage_cache_fields_deserialise() {
        let json = r#"{"input_tokens":100,"output_tokens":50,"cache_creation_input_tokens":200,"cache_read_input_tokens":800,"inference_geo":"au"}"#;
        let usage: ApiUsage = serde_json::from_str(json).unwrap();
        assert_eq!(usage.input_tokens, Some(100));
        assert_eq!(usage.output_tokens, Some(50));
        assert_eq!(usage.cache_creation_input_tokens, Some(200));
        assert_eq!(usage.cache_read_input_tokens, Some(800));
        assert_eq!(usage.inference_geo.as_deref(), Some("au"));
        assert!(usage.total_tokens.is_none());
    }

    #[test]
    fn test_api_usage_chat_compat_fields_deserialise() {
        let json = r#"{"prompt_tokens":120,"completion_tokens":30,"total_tokens":150}"#;
        let usage: ApiUsage = serde_json::from_str(json).unwrap();
        assert_eq!(usage.input_tokens, Some(120));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.total_tokens, Some(150));
        assert!(usage.cache_creation_input_tokens.is_none());
        assert!(usage.cache_read_input_tokens.is_none());
    }

    #[test]
    fn test_content_block_text_with_citations_deserialises() {
        let json = r#"{"type":"text","text":"hello","citations":[{"type":"char_location","start":0,"end":5}]}"#;
        let block: ContentBlock = serde_json::from_str(json).unwrap();
        match block {
            ContentBlock::Text { text, citations } => {
                assert_eq!(text, "hello");
                let cites = citations.expect("citations must be present");
                assert_eq!(cites.len(), 1);
            }
            other => panic!("expected Text variant, got {:?}", other),
        }
    }

    #[test]
    fn test_content_block_server_tool_use_deserialises() {
        let json = r#"{"type":"server_tool_use","id":"srvtoolu_01","name":"web_search","input":{"query":"test"}}"#;
        let block: ContentBlock = serde_json::from_str(json).unwrap();
        match block {
            ContentBlock::ServerToolUse { id, name, input } => {
                assert_eq!(id, "srvtoolu_01");
                assert_eq!(name, "web_search");
                assert_eq!(input["query"], "test");
            }
            other => panic!("expected ServerToolUse variant, got {:?}", other),
        }
    }

    #[test]
    fn test_content_block_web_search_tool_result_deserialises() {
        let json = r#"{"type":"web_search_tool_result","tool_use_id":"srvtoolu_01","content":[{"type":"web_search_result","url":"https://example.com","title":"Example"}]}"#;
        let block: ContentBlock = serde_json::from_str(json).unwrap();
        match block {
            ContentBlock::WebSearchToolResult {
                tool_use_id,
                content,
            } => {
                assert_eq!(tool_use_id, "srvtoolu_01");
                assert!(content.is_array());
            }
            other => panic!("expected WebSearchToolResult variant, got {:?}", other),
        }
    }

    #[test]
    fn test_api_usage_extended_fields_deserialise() {
        let json = r#"{
            "input_tokens":100,"output_tokens":50,
            "cache_creation_input_tokens":200,"cache_read_input_tokens":800,
            "service_tier":"standard","web_search_requests":3,"inference_geo":"au",
            "cache_creation":{"type":"ephemeral","duration":"5m"}
        }"#;
        let usage: ApiUsage = serde_json::from_str(json).unwrap();
        assert_eq!(usage.input_tokens, Some(100));
        assert_eq!(usage.service_tier.as_deref(), Some("standard"));
        assert_eq!(usage.web_search_requests, Some(3));
        assert_eq!(usage.inference_geo.as_deref(), Some("au"));
        assert!(usage.cache_creation.is_some());
    }

    #[test]
    fn test_api_usage_chat_compat_detail_breakdowns_deserialise() {
        let json = r#"{
            "prompt_tokens":120,"completion_tokens":30,"total_tokens":150,
            "prompt_tokens_details":{"cached_tokens":80,"audio_tokens":0},
            "completion_tokens_details":{"reasoning_tokens":10,"audio_tokens":0,"accepted_prediction_tokens":5,"rejected_prediction_tokens":2}
        }"#;
        let usage: ApiUsage = serde_json::from_str(json).unwrap();
        assert_eq!(usage.input_tokens, Some(120));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.total_tokens, Some(150));
        let prompt_details = usage.prompt_tokens_details.expect("prompt details");
        assert_eq!(prompt_details.cached_tokens, Some(80));
        let completion_details = usage.completion_tokens_details.expect("completion details");
        assert_eq!(completion_details.reasoning_tokens, Some(10));
        assert_eq!(completion_details.accepted_prediction_tokens, Some(5));
        assert_eq!(completion_details.rejected_prediction_tokens, Some(2));
    }

    #[test]
    fn test_tool_use_metadata_serialises_when_present() {
        let block = ContentBlock::ToolUse {
            id: "call_abc".into(),
            name: "read_file".into(),
            input: serde_json::json!({"path":"src/lib.rs"}),
            metadata: Some(ToolUseMetadata {
                call_type: Some("function".into()),
                choice_index: Some(1),
            }),
        };

        let json = serde_json::to_value(&block).unwrap();
        assert_eq!(json["metadata"]["call_type"], "function");
        assert_eq!(json["metadata"]["choice_index"], 1);
    }
}
