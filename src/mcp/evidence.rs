use super::*;
use crate::tool_evidence::{Evidence, Omission, Outcome, Part, Source};

pub(super) fn convert(result: &CallToolResult, schema: Option<&Value>) -> Evidence {
    let mut evidence = Evidence::new(
        Source::Mcp,
        if result.is_error.unwrap_or_default() {
            Outcome::ToolError
        } else {
            Outcome::Success
        },
    );
    if evidence.outcome == Outcome::Success
        && let Some(schema) = schema
        && !result.structured_content.as_ref().is_some_and(|v| {
            jsonschema::validator_for(schema).is_ok_and(|validator| validator.is_valid(v))
        })
    {
        evidence.outcome = Outcome::InvalidOutput;
        return evidence;
    }
    evidence.structured = result.structured_content.clone();
    for (index, item) in result.content.iter().enumerate() {
        let value = serde_json::to_value(item).unwrap_or_default();
        if let Some(a) = value.get("annotations") {
            evidence.annotations.insert(index.to_string(), a.clone());
        }
        let field = |v: &Value, key: &str| v[key].as_str().map(str::to_owned);
        let part =
            match value["type"].as_str() {
                Some("text") => {
                    let text = field(&value, "text").unwrap_or_default();
                    if evidence.structured.as_ref().is_some_and(|s| {
                        serde_json::from_str::<Value>(&text).as_ref().ok() == Some(s)
                    }) {
                        Part::StructuredFallback
                    } else {
                        Part::Text { text }
                    }
                }
                Some("resource" | "resource_link") => {
                    let resource = value.get("resource").unwrap_or(&value);
                    let uri = resource["uri"]
                        .as_str()
                        .and_then(|uri| uri.split(['?', '#']).next())
                        .filter(|s| {
                            !s.is_empty()
                                && !s.contains('@')
                                && !s.to_ascii_lowercase().starts_with("file:")
                        })
                        .map(str::to_owned);
                    if uri.is_none() {
                        Part::Omitted {
                            reason: Omission::Restricted,
                        }
                    } else if resource.get("blob").is_some() {
                        Part::Media {
                            mime: field(resource, "mimeType"),
                            reason: Omission::Binary,
                        }
                    } else {
                        Part::Resource {
                            uri,
                            mime: field(resource, "mimeType"),
                            text: field(resource, "text"),
                        }
                    }
                }
                Some("image" | "audio") => Part::Media {
                    mime: field(&value, "mimeType"),
                    reason: Omission::Binary,
                },
                _ => Part::Omitted {
                    reason: Omission::Unsupported,
                },
            };
        evidence.parts.push(part);
    }
    evidence.bound()
}
