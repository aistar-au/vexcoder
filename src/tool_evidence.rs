//! Bounded public evidence. Task, pulse and runtime call ID belong to the enclosing
//! runtime event. Never include raw media, protocol secrets or exception text.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const LIMIT: usize = 16384;
const MAX_PARTS: usize = 64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Builtin,
    Mcp,
    ServerTool,
    WebSearch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    ToolError,
    Transport,
    Timeout,
    InvalidOutput,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Part {
    Text {
        text: String,
    },
    StructuredFallback,
    Resource {
        uri: Option<String>,
        mime: Option<String>,
        text: Option<String>,
    },
    Media {
        mime: Option<String>,
        reason: Omission,
    },
    Omitted {
        reason: Omission,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Omission {
    Binary,
    Unsupported,
    Budget,
    Restricted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: Source,
    pub outcome: Outcome,
    pub provider_id: Option<String>,
    pub parts: Vec<Part>,
    pub structured: Option<Value>,
    pub citations: Vec<Value>,
    pub annotations: std::collections::BTreeMap<String, Value>,
    /// Model text is consumed before publishing the bounded record.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) full_text: Option<String>,
}

fn secret(key: &str) -> bool {
    [
        "token",
        "secret",
        "password",
        "authorization",
        "signature",
        "base64",
        "encrypted",
        "cookie",
        "api_key",
    ]
    .iter()
    .any(|part| key.contains(part))
        || matches!(key, "data" | "blob" | "_meta" | "result_type")
}

fn sanitize(value: &mut Value) {
    match value {
        Value::Object(map) => map.retain(|key, item| {
            let name = key.to_ascii_lowercase();
            if matches!(name.as_str(), "_meta" | "signature" | "result_type") {
                return false;
            }
            if secret(&name) {
                *item = "[not shown]".into();
            } else {
                sanitize(item);
            }
            true
        }),
        Value::Array(items) => items.iter_mut().for_each(sanitize),
        Value::String(text)
            if text.starts_with("data:")
                || (text.len() > 4096 && !text.contains(char::is_whitespace)) =>
        {
            *text = format!("[{} bytes not shown]", text.len());
        }
        other if restricted(other) => *other = "[not shown]".into(),
        _ => {}
    }
}

pub(crate) fn restricted(value: &Value) -> bool {
    match value {
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| secret(&k.to_ascii_lowercase()) || restricted(v)),
        Value::Array(items) => items.iter().any(restricted),
        Value::String(text) => {
            text.starts_with("data:")
                || text.contains("ghp_")
                || text.contains("github_pat_")
                || text.contains("Bearer ")
        }
        _ => false,
    }
}

impl Evidence {
    pub fn new(source: Source, outcome: Outcome) -> Self {
        Self {
            source,
            outcome,
            provider_id: None,
            parts: vec![],
            structured: None,
            citations: vec![],
            annotations: Default::default(),
            full_text: None,
        }
    }
    pub fn bound(mut self) -> Self {
        let wire = serde_json::to_value(&self).expect("serializable evidence");
        let mut sanitized = self.structured.clone();
        if let Some(value) = &mut sanitized {
            sanitize(value);
        }
        let reason = if restricted(&wire) || sanitized != self.structured {
            Omission::Restricted
        } else if self.parts.len() > MAX_PARTS || wire.to_string().len() > LIMIT {
            Omission::Budget
        } else {
            return self;
        };
        if self.source == Source::Mcp {
            self.structured = sanitized;
            for part in &mut self.parts {
                if let Part::Text { text }
                | Part::Resource {
                    text: Some(text), ..
                } = part
                    && restricted(&Value::String(text.clone()))
                {
                    *text = "[not shown]".into();
                }
            }
            self.full_text = Some(self.projection());
        }
        self.parts = vec![Part::Omitted { reason }];
        self.structured = None;
        self.annotations.clear();
        self.citations.clear();
        if self
            .provider_id
            .as_ref()
            .is_some_and(|s| s.len() > 256 || restricted(&Value::String(s.clone())))
        {
            self.provider_id = None;
        }
        self
    }
    pub fn text(source: Source, text: String, is_error: bool) -> Self {
        let mut result = Self::new(
            source,
            if is_error {
                Outcome::ToolError
            } else {
                Outcome::Success
            },
        );
        result.parts.push(Part::Text { text });
        result.bound()
    }
    pub fn as_result(&self) -> anyhow::Result<String> {
        let text = self.full_text.clone().unwrap_or_else(|| self.projection());
        if self.outcome == Outcome::Success {
            Ok(text)
        } else {
            Err(anyhow::Error::new(self.outcome.clone()).context(text))
        }
    }
    pub fn projection(&self) -> String {
        let mut parts = vec![];
        if let Some(value) = &self.structured {
            parts.push(value.to_string());
        }
        for part in &self.parts {
            match part {
                Part::Text { text }
                | Part::Resource {
                    text: Some(text), ..
                } => parts.push(text.clone()),
                Part::StructuredFallback => {}
                Part::Resource { .. } | Part::Media { .. } | Part::Omitted { .. } => {
                    parts.push("[content omitted]".into())
                }
            }
        }
        if parts.is_empty() {
            return match self.outcome {
                Outcome::Success => "No textual output",
                Outcome::ToolError => "Tool returned an error",
                Outcome::Transport => "Transport failed",
                Outcome::Timeout => "Tool timed out",
                Outcome::InvalidOutput => "Invalid structured output",
            }
            .into();
        }
        parts.join("\n\n")
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tool outcome {self:?}")
    }
}
impl std::error::Error for Outcome {}
