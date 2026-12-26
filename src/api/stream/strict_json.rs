//! One duplicate-aware visitor for requests, v1, provider frames and arguments.
use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::fmt;

// Provider extensions may repeat metadata fields. A later top-level
// envelope marker still makes the entire record strict.
struct Parsed(Value, bool);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Strict,
    Transport,
    Provider,
    Opaque,
}

impl Scope {
    fn child(self, key: &str) -> Self {
        match self {
            Self::Strict | Self::Opaque => self,
            Self::Transport | Self::Provider => match key {
                "choices" | "message" | "delta" | "content" | "content_block" => Self::Provider,
                "id" | "index" | "name" | "type" | "text" | "tool_use_id" | "tool_calls"
                | "function" | "input" | "arguments" | "partial_json" | "refusal"
                | "finish_reason" | "stop_reason" | "stop_sequence" => Self::Strict,
                _ => Self::Opaque,
            },
        }
    }

    fn decode(self, bytes: &[u8]) -> serde_json::Result<Value> {
        let mut deserializer = serde_json::Deserializer::from_slice(bytes);
        let Parsed(value, _) = self.deserialize(&mut deserializer)?;
        deserializer.end()?;
        Ok(value)
    }
}

impl<'de> DeserializeSeed<'de> for Scope {
    type Value = Parsed;

    fn deserialize<D: Deserializer<'de>>(self, de: D) -> Result<Self::Value, D::Error> {
        de.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Scope {
    type Value = Parsed;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON without repeated keys")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Parsed, E> {
        Ok(Parsed(Value::Bool(v), false))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Parsed, E> {
        Ok(Parsed(v.into(), false))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Parsed, E> {
        Ok(Parsed(v.into(), false))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<Parsed, E> {
        Number::from_f64(v)
            .map(|n| Parsed(Value::Number(n), false))
            .ok_or_else(|| E::custom("number out of range"))
    }
    fn visit_str<E>(self, v: &str) -> Result<Parsed, E> {
        Ok(Parsed(Value::String(v.to_owned()), false))
    }
    fn visit_unit<E>(self) -> Result<Parsed, E> {
        Ok(Parsed(Value::Null, false))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Parsed, A::Error> {
        let mut out = Vec::new();
        let mut repeated = false;
        while let Some(Parsed(value, dup)) = seq.next_element_seed(self)? {
            repeated |= dup;
            out.push(value);
        }
        Ok(Parsed(Value::Array(out), repeated))
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<Parsed, A::Error> {
        let mut out = Map::new();
        let mut repeated = false;
        while let Some(key) = map.next_key::<String>()? {
            if self == Scope::Transport && ENVELOPE_MARKERS.contains(&key.as_str()) {
                if repeated {
                    return Err(A::Error::custom("repeated object key"));
                }
                self = Scope::Strict;
            }
            let child = self.child(&key);
            // MapAccess returns decoded keys, so escapes cannot disguise a
            // collision. Reject before reading or inserting the second value.
            if out.contains_key(&key) {
                if child != Scope::Opaque {
                    return Err(A::Error::custom("repeated object key"));
                }
                repeated = true;
            }
            let Parsed(value, nested) = map.next_value_seed(child)?;
            repeated |= nested;
            out.insert(key, value);
        }
        Ok(Parsed(Value::Object(out), repeated))
    }
}

pub(crate) struct StrictValue(pub(crate) Value);

impl<'de> serde::Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        Scope::Strict
            .deserialize(de)
            .map(|Parsed(value, _)| Self(value))
    }
}

pub(crate) fn parse(text: &str) -> serde_json::Result<Value> {
    parse_bytes(text.as_bytes())
}

pub(crate) fn parse_bytes(bytes: &[u8]) -> serde_json::Result<Value> {
    Scope::Strict.decode(bytes)
}

pub(crate) fn transport(text: &str) -> serde_json::Result<Value> {
    Scope::Transport.decode(text.as_bytes())
}

const ENVELOPE_MARKERS: &[&str] = &[
    "version",
    "task_id",
    "pulse",
    "turn",
    "seq",
    "frame_id",
    "signal",
    "parent_frame_id",
    "emitted_at",
    "request_id",
    "source",
];

pub(crate) fn claims_envelope(value: &Value) -> bool {
    ENVELOPE_MARKERS.iter().any(|key| value.get(*key).is_some())
}

#[cfg(test)]
mod tests {
    use super::{claims_envelope, parse, transport};
    use crate::runtime::RuntimeRequest;

    #[test]
    fn repeated_keys_fail_at_every_depth_and_values_are_unchanged() {
        for text in [
            r#"{"a":1,"a":1}"#,
            r#"{"x":[{"b":null,"b":2}]}"#,
            r#"{"a":1,"\u0061":2}"#,
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        let text =
            r#"{"i":-3,"u":18446744073709551615,"f":1.5,"s":"é","n":null,"b":true,"l":[[],{}]}"#;
        assert_eq!(
            parse(text).unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
        assert!(parse(&"[".repeat(200)).is_err());
    }

    #[test]
    fn opaque_provider_metadata_is_lenient_but_never_authorizes_a_duplicate_call() {
        let metadata = r#"{"choices":[],"metadata":{"id":"a","id":"b","signal":1}}"#;
        let value = transport(metadata).unwrap();
        assert!(!claims_envelope(&value));
        assert_eq!(value["metadata"]["id"], "b");
        assert!(parse(metadata).is_err());
        for text in [
            r#"{"metadata":{"id":"a","id":"b"},"version":1}"#,
            r#"{"version":1,"metadata":{"id":"a","id":"b"}}"#,
            r#"{"signal":{"arguments":[{"path":"a","p\u0061th":"b"}]}}"#,
            r#"{"content_block":{"input":{"x":[{"a":1,"a":2}]}}}"#,
            r#"{"content":[{"input":{"x":0,"x":0}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"id":1,"\u0069d":1}]}}]}"#,
            r#"{"choices":[{"message":{"tool_calls":[{"function":{"a":1,"a":2}}]}}]}"#,
            r#"{"delta":{"partial_json":"{","partial_json":"}"}}"#,
            r#"{"choices":[],"choices":[]}"#,
        ] {
            assert!(transport(text).unwrap_err().is_data(), "{text}");
        }
        assert!(parse(r#"{"k":1,"k":!"#).unwrap_err().is_data());
        assert!(parse("{} {}").unwrap_err().is_syntax());
    }

    #[test]
    fn typed_requests_reject_repeated_and_unknown_fields() {
        let text = r#"{"type":"submit_input","request_id":"a","request_id":"b","input":"x"}"#;
        assert!(serde_json::from_str::<RuntimeRequest>(text).is_err());
        let text = r#"{"type":"submit_input","request_id":"a","input":"x","other":1}"#;
        assert!(serde_json::from_str::<RuntimeRequest>(text).is_err());
    }
}
