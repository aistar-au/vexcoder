use super::calls::InitialInput;
use super::*;
use crate::api::stream::provider::{ProviderDelta, ProviderStreamItem};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ProviderContentBlock {
    Text {
        text: String,
        #[serde(default)]
        citations: Vec<Value>,
    },
    ToolUse {
        id: String,
        name: String,
        #[serde(default)]
        input: InitialInput,
        #[serde(default)]
        metadata: Option<Value>,
    },
    ToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: Value,
        #[serde(default)]
        is_error: bool,
    },
    Thinking {
        #[serde(default)]
        signature: Option<String>,
    },
    ThinkingData,
    ServerToolUse {
        id: String,
        name: String,
    },
    WebSearchToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: Value,
    },
}

impl<Source> FrameBuilder<Source> {
    pub(crate) fn normalize_provider_stream_item(&mut self, item: ProviderStreamItem) -> Frames {
        if matches!(item, ProviderStreamItem::Ping) {
            return Ok(Vec::new());
        }
        let mut frames = self.protocol_start(ModelProtocol::MessagesV1)?;
        match item {
            ProviderStreamItem::MessageStart { message } => {
                if self.protocol_ingress.message_started
                    || !self.protocol_ingress.seen.is_empty()
                    || message._content.is_some_and(|c| !c.is_empty())
                {
                    frames.push(self.provider_fault(Fault::Identity)?);
                    return Ok(frames);
                }
                self.protocol_ingress.message_started = true;
                if let Some(usage) = message.usage {
                    frames.extend(self.usage(usage)?);
                }
                let mut metadata = message_start_metadata(message.metadata).unwrap_or_default();
                metadata.response_id = Some(message.id);
                metadata.model = Some(message.model);
                frames.push(self.metadata(metadata)?);
            }
            ProviderStreamItem::ContentBlockStart {
                index,
                content_block,
            } => {
                frames.extend(self.start_block(index, content_block)?);
            }
            ProviderStreamItem::ContentBlockDelta { index, delta } => {
                frames.extend(self.block_delta(index, delta)?);
            }
            ProviderStreamItem::ContentBlockStop { index } => {
                match self.protocol_ingress.blocks.remove(&index) {
                    Some(Block::Text(mut normaliser)) => {
                        frames.extend(self.close_text(index, &mut normaliser)?)
                    }
                    Some(Block::Tool) => {
                        if let Err(fault) = self.protocol_ingress.calls.close_block(index) {
                            frames.push(self.provider_fault(fault)?);
                        }
                    }
                    Some(Block::Opaque | Block::Thinking) => {}
                    None => frames.push(self.provider_fault(Fault::Index)?),
                }
            }
            ProviderStreamItem::MessageDelta { delta, usage } => {
                if let Some(usage) = usage {
                    frames.extend(self.usage(usage)?);
                }
                if delta.stop_sequence.is_some()
                    && !matches!(
                        delta.stop_reason.as_deref(),
                        Some("stop_sequence" | "end_turn")
                    )
                {
                    frames.push(self.emit_protocol_ingress_error(
                        "invalid_stop_sequence".into(),
                        "Stop sequence requires a matching reason".into(),
                    )?);
                } else if delta.metadata.is_some()
                    || delta.stop_reason.is_some()
                    || delta.refusal.is_some()
                {
                    let mut metadata = delta.metadata.unwrap_or_default();
                    if let Some(reason) = &delta.stop_reason {
                        self.protocol_ingress
                            .stop(reason, ModelProtocol::MessagesV1);
                    }
                    metadata.stop_reason = delta.stop_reason;
                    metadata.stop_sequence = delta.stop_sequence;
                    metadata.refusal = delta.refusal.or(metadata.refusal);
                    if metadata.refusal.is_some() {
                        self.protocol_ingress.failure = Some(Fault::Incomplete);
                    }
                    frames.push(self.metadata(metadata)?);
                }
            }
            ProviderStreamItem::MessageStop => {
                self.protocol_ingress.terminated = true;
                self.protocol_ingress.answer_ended = true;
            }
            ProviderStreamItem::Ping => {}
            ProviderStreamItem::Unknown => frames.push(self.emit_protocol_ingress_error(
                "unknown_provider_event".into(),
                "Unsupported provider event".into(),
            )?),
            ProviderStreamItem::Error { error } => {
                frames.push(self.emit_protocol_ingress_error(error.error_type, error.message)?);
            }
        }
        Ok(frames)
    }

    fn start_block(&mut self, index: usize, value: Value) -> Frames {
        if index > MAX_TOOL_CALL_INDEX || self.protocol_ingress.answer_ended {
            return Ok(vec![self.provider_fault(Fault::Index)?]);
        }
        let Ok(block) = serde_json::from_value::<ProviderContentBlock>(value) else {
            return Ok(vec![self.emit_protocol_ingress_error(
                "provider_content_block_start_decode".into(),
                format!("Invalid provider content block at index {index}"),
            )?]);
        };

        // The final Messages chunk can repeat an open header before its
        // last delta. Keep the original buffer and append that delta once.
        if !self.protocol_ingress.seen.insert(index) {
            let status = match (self.protocol_ingress.blocks.get(&index), block) {
                (Some(Block::Text(_)), ProviderContentBlock::Text { .. }) => Ok(()),
                (
                    Some(Block::Tool),
                    ProviderContentBlock::ToolUse {
                        id,
                        name,
                        input,
                        metadata: None,
                    },
                ) if match &input {
                    InitialInput::Missing => true,
                    InitialInput::Object(map) => map.is_empty(),
                } =>
                {
                    self.protocol_ingress.calls.repeat(index, &id, &name)
                }
                (Some(Block::Tool), _) => Err(Fault::Identity),
                _ => Err(Fault::Index),
            };
            if let Err(fault) = status {
                return Ok(vec![self.provider_fault(fault)?]);
            }
            return Ok(Vec::new());
        }
        let mut frames = Vec::new();
        let kind = match block {
            ProviderContentBlock::Text { text, citations } => {
                if !citations.is_empty() {
                    frames.push(
                        self.provider_annotation("citations", Some(Value::Array(citations)))?,
                    );
                }
                frames.extend(self.text_start(index, &text)?);
                return Ok(frames);
            }
            ProviderContentBlock::ToolUse {
                id,
                name,
                input,
                metadata,
            } => {
                if let Some(metadata) = metadata {
                    frames.push(self.provider_annotation(
                        "tool_metadata",
                        Some(serde_json::json!({"id":id,"metadata":metadata})),
                    )?);
                }
                if let Err(fault) = self.protocol_ingress.calls.start(index, id, name, input) {
                    frames.push(self.provider_fault(fault)?);
                    return Ok(frames);
                }
                Block::Tool
            }
            ProviderContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => {
                frames.push(self.provider_result(&tool_use_id, content, is_error, false)?);
                Block::Opaque
            }
            ProviderContentBlock::WebSearchToolResult {
                tool_use_id,
                content,
            } => {
                frames.push(self.provider_result(&tool_use_id, content, false, true)?);
                Block::Opaque
            }
            ProviderContentBlock::ServerToolUse { id, name } => {
                self.protocol_ingress.server_names.insert(id, name);
                Block::Opaque
            }
            ProviderContentBlock::Thinking { signature } => {
                self.protocol_ingress.reasoning = true;
                if signature.is_some() {
                    frames.push(self.provider_annotation("signature", None)?);
                }
                Block::Thinking
            }
            ProviderContentBlock::ThinkingData => {
                self.protocol_ingress.reasoning = true;
                Block::Thinking
            }
        };
        self.protocol_ingress.blocks.insert(index, kind);
        Ok(frames)
    }

    fn block_delta(&mut self, index: usize, delta: ProviderDelta) -> Frames {
        if self.protocol_ingress.answer_ended {
            return Ok(vec![self.provider_fault(Fault::Index)?]);
        }
        let kind = self.protocol_ingress.blocks.get_mut(&index);
        if matches!(kind, Some(Block::Opaque)) {
            return Ok(Vec::new());
        }
        if matches!(kind, Some(Block::Tool)) {
            if delta.delta_type.as_deref() != Some("input_json_delta")
                || delta.text.is_some()
                || delta.thinking.is_some()
                || delta.signature.is_some()
                || delta.citation.is_some()
            {
                return Ok(vec![self.provider_fault(Fault::Arguments)?]);
            }
            if let Some(fragment) = delta.partial_json {
                return match self.protocol_ingress.calls.append(index, fragment) {
                    Ok(()) => Ok(Vec::new()),
                    Err(fault) => Ok(vec![self.provider_fault(fault)?]),
                };
            }
            return Ok(vec![self.provider_fault(Fault::Arguments)?]);
        }
        if delta.partial_json.is_some() || delta.delta_type.as_deref() == Some("input_json_delta") {
            return Ok(vec![self.provider_fault(Fault::Index)?]);
        }
        if delta.signature.is_some() {
            return Ok(vec![self.provider_annotation("signature", None)?]);
        }
        if delta.citation.is_some() {
            return Ok(vec![self.provider_annotation("citation", delta.citation)?]);
        }
        if delta.thinking.is_some() || matches!(kind, Some(Block::Thinking)) {
            self.protocol_ingress.reasoning = true;
            return Ok(Vec::new());
        }
        if let Some(text) = delta.text {
            if let Some(Block::Text(normaliser)) = kind {
                let chunks = normaliser.normalise(&text);
                return self.emit_chunks(index, chunks);
            }
            // Some endpoints omit the text start. Never infer a tool block.
            if index <= MAX_TOOL_CALL_INDEX && self.protocol_ingress.seen.insert(index) {
                return self.text_start(index, &text);
            }
            return Ok(vec![self.provider_fault(Fault::Index)?]);
        }
        Ok(Vec::new())
    }
}
