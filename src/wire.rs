//! Shared checks for the published v1 wire values, before any Serde defaults.
pub(crate) mod scoped;
use jsonschema::{ValidationError, error::ValidationErrorKind};
use serde_json::Value;
use std::sync::LazyLock;

pub(crate) const MAX_FRAME_BYTES: usize = 128 * 1024;

fn compile(schema: &str) -> jsonschema::Validator {
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&serde_json::from_str(schema).expect("committed v1 schema"))
        .expect("valid v1 schema")
}

static ENVELOPE: LazyLock<jsonschema::Validator> =
    LazyLock::new(|| compile(include_str!("../schemas/runtime_envelope_v1.json")));
pub(crate) static REQUEST: LazyLock<jsonschema::Validator> =
    LazyLock::new(|| compile(include_str!("../schemas/runtime_request_v1.json")));

pub(crate) fn validate(value: &Value) -> anyhow::Result<()> {
    ENVELOPE.validate(value).map_err(|error| {
        // Never include tool values or provider output in wire diagnostics.
        let path = failing_path(&error);
        anyhow::anyhow!("invalid_runtime_envelope: schema violation at ${path}")
    })
}

fn tag_mismatch(error: &ValidationError<'_>) -> bool {
    let field = match error.kind() {
        ValidationErrorKind::Constant { .. } => error.instance_path().as_str().rsplit('/').next(),
        ValidationErrorKind::Required { property } => property.as_str(),
        _ => None,
    };
    matches!(field, Some("type" | "kind"))
}

fn failing_path(error: &ValidationError<'_>) -> String {
    let path = error.instance_path().as_str().replace('/', ".");
    let field = match error.kind() {
        ValidationErrorKind::OneOfNotValid { context } => {
            // v1 unions are tagged. Ignore errors from unrelated variants,
            // or report the tag itself if none of the variants matched.
            let detail = context
                .iter()
                .find(|branch| !branch.iter().any(tag_mismatch))
                .and_then(|branch| branch.first())
                .or_else(|| context.iter().flatten().find(|e| tag_mismatch(e)));
            return detail.map(failing_path).unwrap_or(path);
        }
        ValidationErrorKind::Required { property } => property.as_str(),
        ValidationErrorKind::AdditionalProperties { unexpected } => {
            // An unknown property name is untrusted. Keep only short field
            // names that cannot inject log lines or extra path segments.
            unexpected.first().map(|name| {
                if (1..=64).contains(&name.len())
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    name.as_str()
                } else {
                    "<unknown>"
                }
            })
        }
        _ => None,
    };
    match field {
        Some(name) => format!("{path}.{name}"),
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn envelope_failures_identify_the_field_without_echoing_values() {
        let frame = json!({
            "version": 1, "task_id": "private", "pulse": 1, "seq": 1,
            "frame_id": "evt:private:1:1", "source": "runtime",
            "emitted_at": "2026-12-26T03:04:05Z", "signal": {"type":"pulse_start"}
        });
        validate(&frame).unwrap();
        for (key, value, path) in [
            ("emitted_at", json!("private"), "emitted_at"),
            ("version", json!(2), "version"),
            ("pulse", json!("private"), "pulse"),
            ("turn", json!("private"), "turn"),
            ("extra", json!("private"), "extra"),
            ("extra\nprivate", json!(1), "<unknown>"),
            (
                "signal",
                json!({"type":"history_removed","before":4,"after":3}),
                "signal.type",
            ),
            ("signal", json!({"type":"private"}), "signal.type"),
            (
                "signal",
                json!({"type":"pulse_start","extra":"private"}),
                "signal.extra",
            ),
            ("signal", json!({"type":"transcript_line"}), "signal.line"),
            (
                "signal",
                json!({"type":"tool_call_status_updated","status":"pending",
                "tool_call_id": format!("tx_{}", "a".repeat(32))}),
                "signal.tool_call_id",
            ),
            (
                "signal",
                json!({"type":"transcript_block_start","index":0,
                "block":{"type":"final_text","content":false}}),
                "signal.block.content",
            ),
        ] {
            let mut invalid = frame.clone();
            invalid[key] = value;
            assert_eq!(
                validate(&invalid).unwrap_err().to_string(),
                format!("invalid_runtime_envelope: schema violation at $.{path}")
            );
        }
        let mut missing = frame;
        missing.as_object_mut().unwrap().remove("emitted_at");
        assert_eq!(
            validate(&missing).unwrap_err().to_string(),
            "invalid_runtime_envelope: schema violation at $.emitted_at"
        );
    }
}
