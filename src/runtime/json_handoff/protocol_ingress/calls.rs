//! Native call state belongs to one provider round. Completion order must
//! never reorder two calls or change the first identity bound to an index.
use super::{CallOrigin, ModelProtocol};
use crate::api::stream::chat_compat::ChatCompatToolCallDelta;
use crate::api::stream::text_normaliser::MAX_ARGUMENT_BYTES;
use crate::api::stream::{MAX_TOOL_CALL_INDEX, strict_json};
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) enum InitialInput {
    #[default]
    Missing,
    Object(Map<String, Value>),
}

impl<'de> Deserialize<'de> for InitialInput {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Map::<String, Value>::deserialize(d).map(Self::Object)
    }
}

pub(super) struct Candidate {
    pub index: usize,
    pub name: String,
    pub input: Value,
    pub origin: CallOrigin,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Fault {
    Index,
    Identity,
    Arguments,
    Oversized,
    BrokenText,
    Incomplete,
    TextLimit,
    Cut,
    NoAnswer,
}

impl Fault {
    pub(super) fn diagnostic(self) -> (&'static str, &'static str) {
        match self {
            Self::Index => (
                "invalid_tool_index",
                "Invalid or reused block or choice index",
            ),
            Self::Identity => (
                "invalid_tool_identity",
                "Missing or conflicting call identity",
            ),
            Self::Arguments => (
                "incomplete_tool_arguments",
                "Expected one complete tool argument object",
            ),
            Self::Oversized => (
                "tool_arguments_too_large",
                "Tool arguments exceed 1048576 bytes",
            ),
            Self::BrokenText => (
                "tool_call_in_text",
                "The written tool call was incomplete or invalid",
            ),
            Self::Incomplete | Self::TextLimit => (
                "incomplete_response",
                "The provider did not complete the answer",
            ),
            Self::Cut => ("cut_tool_call", "The output limit interrupted a tool call"),
            Self::NoAnswer => ("empty_answer", "Only private reasoning was returned"),
        }
    }
}

enum Assembly {
    Initial(InitialInput),
    Fragments(String),
    Complete(Value),
    Rejected(String),
}

struct Native {
    id: String,
    name: String,
    arguments: Assembly,
    repeated: bool,
}

impl Native {
    fn append(&mut self, fragment: String) -> Result<(), Fault> {
        match &mut self.arguments {
            Assembly::Initial(InitialInput::Object(map)) if !map.is_empty() => {
                return Err(Fault::Arguments);
            }
            Assembly::Initial(_) => {
                if fragment.len() > MAX_ARGUMENT_BYTES {
                    return Err(Fault::Oversized);
                }
                self.arguments = Assembly::Fragments(fragment);
            }
            Assembly::Fragments(buffer) => {
                if fragment.len() > MAX_ARGUMENT_BYTES - buffer.len() {
                    return Err(Fault::Oversized);
                }
                buffer.push_str(&fragment);
            }
            Assembly::Complete(_) | Assembly::Rejected(_) => return Err(Fault::Index),
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), Fault> {
        self.arguments = match &mut self.arguments {
            Assembly::Initial(InitialInput::Missing) => return Err(Fault::Arguments),
            Assembly::Initial(InitialInput::Object(map)) => {
                let input = Value::Object(std::mem::take(map));
                if input.to_string().len() > MAX_ARGUMENT_BYTES {
                    return Err(Fault::Oversized);
                }
                Assembly::Complete(input)
            }
            Assembly::Fragments(buffer) => {
                let raw = std::mem::take(buffer);
                match strict_json::parse(&raw) {
                    Ok(input @ Value::Object(_)) => Assembly::Complete(input),
                    // For a repeated header the final stop decides whether the
                    // incomplete call was cut or malformed. Neither can run.
                    Err(_) if self.repeated => Assembly::Rejected(raw),
                    // A duplicate member is an ambiguous binding, not a correction.
                    Err(error) if error.is_data() => return Err(Fault::Arguments),
                    _ => Assembly::Rejected(raw),
                }
            }
            Assembly::Complete(_) | Assembly::Rejected(_) => return Err(Fault::Index),
        };
        Ok(())
    }
}

#[derive(Default)]
struct CutRename {
    path: Option<String>,
    old: Option<String>,
}

impl<'de> serde::de::Visitor<'de> for &mut CutRename {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an edit_file argument object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut fields: A) -> Result<(), A::Error> {
        while let Some(key) = fields.next_key::<String>()? {
            match key.as_str() {
                "path" => self.path = Some(fields.next_value()?),
                "old_str" => self.old = Some(fields.next_value()?),
                _ => {
                    fields.next_value::<serde::de::IgnoredAny>()?;
                }
            }
            if self.path.is_some() && self.old.is_some() {
                break;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Calls {
    native: IndexMap<usize, Native>,
    ids: BTreeSet<String>,
    pub(super) written: Vec<Candidate>,
    pub(super) written_fault: Option<Fault>,
}

impl Calls {
    pub(super) fn start(
        &mut self,
        index: usize,
        id: String,
        name: String,
        input: InitialInput,
    ) -> Result<(), Fault> {
        if index > MAX_TOOL_CALL_INDEX || self.native.contains_key(&index) {
            return Err(Fault::Index);
        }
        if id.trim().is_empty() || name.trim().is_empty() || !self.ids.insert(id.clone()) {
            return Err(Fault::Identity);
        }
        self.native.insert(
            index,
            Native {
                id,
                name,
                arguments: Assembly::Initial(input),
                repeated: false,
            },
        );
        Ok(())
    }

    pub(super) fn repeat(&mut self, index: usize, id: &str, name: &str) -> Result<(), Fault> {
        let call = self.native.get_mut(&index).ok_or(Fault::Index)?;
        if call.id != id || call.name != name {
            return Err(Fault::Identity);
        }
        let Assembly::Fragments(raw) = &call.arguments else {
            return Err(Fault::Index);
        };
        if raw.is_empty() {
            return Err(Fault::Index);
        }
        call.repeated = true;
        Ok(())
    }

    pub(super) fn append(&mut self, index: usize, fragment: String) -> Result<(), Fault> {
        self.native
            .get_mut(&index)
            .ok_or(Fault::Index)?
            .append(fragment)
    }

    pub(super) fn close_block(&mut self, index: usize) -> Result<(), Fault> {
        self.native.get_mut(&index).ok_or(Fault::Index)?.close()
    }

    pub(super) fn chat(&mut self, delta: ChatCompatToolCallDelta) -> Result<(), Fault> {
        let index = delta.index.ok_or(Fault::Index)?;
        let function = delta.function.ok_or(Fault::Identity)?;
        if let Some(call) = self.native.get(&index) {
            if (delta.id.is_some() && delta.call_type.is_some() && function.name.is_some())
                || delta.call_type.as_deref().is_some_and(|t| t != "function")
                || delta.id.as_deref().is_some_and(|id| id != call.id)
                || function
                    .name
                    .as_deref()
                    .is_some_and(|name| name != call.name)
            {
                return Err(Fault::Identity);
            }
        } else {
            if delta.call_type.as_deref() != Some("function") {
                return Err(Fault::Identity);
            }
            self.start(
                index,
                delta.id.ok_or(Fault::Identity)?,
                function.name.ok_or(Fault::Identity)?,
                InitialInput::Missing,
            )?;
        }
        if let Some(fragment) = function.arguments {
            self.append(index, fragment)?;
        }
        Ok(())
    }

    pub(super) fn close_chat(&mut self) -> Result<(), Fault> {
        self.native.values_mut().try_for_each(Native::close)
    }

    // Inspect unfinished fragments only at EOF. Nothing on this path can run.
    pub(super) fn interrupted_arguments(&mut self) -> bool {
        self.native.values_mut().any(|call| match call.arguments {
            Assembly::Fragments(_) => {
                call.close().is_err() || matches!(call.arguments, Assembly::Rejected(_))
            }
            Assembly::Initial(InitialInput::Missing) => true,
            _ => false,
        })
    }

    pub(super) fn has_repeated_start(&self) -> bool {
        self.native.values().any(|call| call.repeated)
    }

    pub(super) fn has_native(&self) -> bool {
        !self.native.is_empty()
    }

    pub(super) fn has_file_edit(&self) -> bool {
        self.native.values().any(|call| {
            matches!(
                call.name.as_str(),
                "edit_file" | "apply_patch" | "write_file" | "rename_file"
            )
        })
    }

    pub(super) fn cut_rename(&self) -> Option<(String, String)> {
        let call = self.native.values().rev().find(|c| c.name == "edit_file")?;
        match &call.arguments {
            Assembly::Complete(value) => Some((
                value["path"].as_str()?.to_owned(),
                value["old_str"].as_str().unwrap_or_default().to_owned(),
            )),
            Assembly::Fragments(text) | Assembly::Rejected(text) => {
                let mut hint = CutRename::default();
                // Only completed fields of a cut call can guide the notice.
                // No value from this visitor can become a dispatch candidate.
                let mut parser = serde_json::Deserializer::from_str(text);
                let _ = serde::Deserializer::deserialize_map(&mut parser, &mut hint);
                Some((hint.path?, hint.old.unwrap_or_default()))
            }
            Assembly::Initial(_) => None,
        }
    }

    pub(super) fn has_candidates(&self) -> bool {
        self.has_native() || !self.written.is_empty() || self.written_fault.is_some()
    }

    pub(super) fn select(self, protocol: ModelProtocol) -> Result<Vec<Candidate>, Fault> {
        if self.native.is_empty() {
            if let Some(fault) = self.written_fault {
                return Err(fault);
            }
            return Ok(self.written);
        }
        self.native
            .into_iter()
            .map(|(index, call)| {
                let (input, origin) = match call.arguments {
                    Assembly::Complete(input) => (input, CallOrigin::Native { id: call.id }),
                    // The worker must pair this diagnostic with the original ID.
                    // It can never construct a checked call from this provenance.
                    Assembly::Rejected(_) if call.repeated => {
                        return Err(Fault::Arguments);
                    }
                    Assembly::Rejected(_) => (
                        Value::Object(Map::new()),
                        CallOrigin::RejectedNative { id: call.id },
                    ),
                    _ => return Err(Fault::Arguments),
                };
                Ok(Candidate {
                    index: index + usize::from(protocol == ModelProtocol::ChatCompat),
                    name: call.name,
                    input,
                    origin,
                })
            })
            .collect()
    }
}
