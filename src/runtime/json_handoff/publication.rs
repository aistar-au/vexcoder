//! Translate private, round-local blocks into pulse-scoped v1 signals.
use super::*;
use crate::api::stream::text_normaliser::MAX_ARGUMENT_BYTES;

#[cfg(test)]
mod tests;

pub(crate) const TEXT_BYTES: usize = 16 * 1024;

pub(super) fn shorten(text: &mut String) {
    if text.len() > TEXT_BYTES {
        let from = text.floor_char_boundary(12 * 1024);
        let to = text.ceil_char_boundary(text.len() - 4 * 1024);
        text.replace_range(from..to, "…");
    }
}

fn parts(text: &str) -> impl Iterator<Item = &str> {
    let mut tail = text;
    std::iter::from_fn(move || {
        if tail.is_empty() {
            return None;
        }
        let n = tail.floor_char_boundary(TEXT_BYTES.min(tail.len()));
        let (part, rest) = tail.split_at(n);
        tail = rest;
        Some(part)
    })
}

impl RuntimeEnvelopeNormalizer {
    pub(crate) fn has_call(&self, id: &str) -> bool {
        self.pending_tool_calls.contains_key(id)
    }
    pub(crate) fn publish_update(
        &mut self,
        update: UiUpdate,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        match update {
            UiUpdate::StreamBlockStart { index, block } => match block {
                StreamBlock::Thinking { .. } => {
                    self.check_block_slot(index)?;
                    self.published_blocks.insert(index, None);
                    Ok(vec![])
                }
                StreamBlock::FinalText { content } => self.start_public_text(index, &content),
                StreamBlock::ToolCall {
                    id,
                    name,
                    input,
                    status: ToolStatus::Pending,
                } => self.publish_call(index, id, name, input),
                StreamBlock::ToolCall {
                    id, name, status, ..
                } => {
                    let pending = self
                        .pending_tool_calls
                        .get(&id)
                        .filter(|p| p.name == name)
                        .ok_or(OrderError::Correlation)?;
                    // Terminal status belongs to the following result. The UI
                    // refreshes the same entry, it does not start another call.
                    if matches!(status, ToolStatus::Complete | ToolStatus::Error) {
                        return Ok(vec![]);
                    }
                    self.reserve(1)?;
                    let signal = RuntimeSignal::ToolCallStatusUpdated {
                        tool_call_id: pending.runtime_id.clone(),
                        status,
                    };
                    Ok(vec![self.next_envelope_with_context(
                        signal,
                        None,
                        Some(pending.start_frame_id.clone()),
                    )?])
                }
                StreamBlock::ToolResult {
                    tool_call_id,
                    mut output,
                    is_error,
                    evidence,
                } => {
                    self.check_block_slot(index)?;
                    shorten(&mut output);
                    let frame = self.record_tool_result(
                        super::ResultReference::Runtime(&tool_call_id),
                        output,
                        is_error,
                        evidence,
                    )?;
                    self.published_blocks.insert(index, None);
                    Ok(vec![frame])
                }
            },
            UiUpdate::StreamBlockDelta { index, delta } => {
                if let Some(id) = self.public_tool_blocks.get(&index).cloned() {
                    return Ok(vec![self.record_tool_call_arguments_delta(&id, &delta)?]);
                }
                match self.published_blocks.get(&index) {
                    Some(Some(public)) => self.publish_text(Some(*public), &delta),
                    Some(None) => Ok(vec![]),
                    None => Err(OrderError::Correlation),
                }
            }
            UiUpdate::StreamBlockComplete { index } => {
                if let Some(id) = self.public_tool_blocks.remove(&index) {
                    self.finish_tool_accumulator(&id);
                    return Ok(vec![]);
                }
                let frames = match self.published_blocks.get(&index).copied() {
                    Some(Some(public)) => self.normalize_ui_update(
                        &UiUpdate::StreamBlockComplete { index: public },
                        None,
                    )?,
                    Some(None) => vec![],
                    None => return Err(OrderError::Correlation),
                };
                self.published_blocks.remove(&index);
                Ok(frames)
            }
            UiUpdate::StreamDelta(text) => self.publish_text(None, &text),
            UiUpdate::TranscriptLine(mut line) => {
                shorten(&mut line);
                self.reserve(1)?;
                let frame = self.preview_at(
                    self.after_close()?,
                    RuntimeSignal::TranscriptLine { line },
                    None,
                    None,
                    None,
                )?;
                let mut frames = self.close_open_final_text_block()?;
                frames.push(self.commit_preview(frame)?);
                Ok(frames)
            }
            other => self.normalize_ui_update(&other, None),
        }
    }

    fn after_close(&self) -> Result<u64, OrderError> {
        self.next_seq
            .checked_add(u64::from(self.open_final_text_block.is_some()))
            .ok_or(OrderError::Exhausted)
    }

    fn check_block_slot(&self, index: usize) -> Result<(), OrderError> {
        if self.public_tool_blocks.contains_key(&index)
            || matches!(self.published_blocks.get(&index), Some(Some(_)))
        {
            return Err(OrderError::Correlation);
        }
        Ok(())
    }

    fn start_public_text(
        &mut self,
        index: usize,
        text: &str,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        self.check_block_slot(index)?;
        let public = self.next_synthetic_block_index;
        let next = public.checked_add(1).ok_or(OrderError::Exhausted)?;
        self.reserve(2 + parts(text).count())?;
        let start = self.preview_at(
            self.after_close()?,
            RuntimeSignal::TranscriptBlockStart {
                index: public,
                block: StreamBlock::FinalText {
                    content: String::new(),
                },
            },
            None,
            None,
            None,
        )?;
        let deltas = self.text_frames(
            public,
            start.seq.checked_add(1).ok_or(OrderError::Exhausted)?,
            text,
        )?;
        let mut frames = self.close_open_final_text_block()?;
        frames.push(self.commit_preview(start)?);
        self.next_synthetic_block_index = next;
        self.block_sources
            .insert(public, RuntimeEnvelopeSource::Model);
        self.published_blocks.insert(index, Some(public));
        for delta in deltas {
            frames.push(self.commit_preview(delta)?);
        }
        Ok(frames)
    }

    fn text_frames(
        &self,
        index: usize,
        mut seq: u64,
        text: &str,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let mut frames = Vec::new();
        for part in parts(text) {
            frames.push(self.preview_at(
                seq,
                RuntimeSignal::TranscriptBlockDelta {
                    index,
                    delta: part.into(),
                },
                None,
                None,
                Some(RuntimeEnvelopeSource::Model),
            )?);
            seq = seq.checked_add(1).ok_or(OrderError::Exhausted)?;
        }
        Ok(frames)
    }

    fn publish_text(
        &mut self,
        index: Option<usize>,
        text: &str,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        if text.is_empty() {
            return Ok(vec![]);
        }
        let block = index.or(self.open_final_text_block);
        let new = block.is_none();
        self.reserve(parts(text).count() + if new { 2 } else { 0 })?;
        let deltas = self.text_frames(
            block.unwrap_or(self.next_synthetic_block_index),
            self.next_seq
                .checked_add(u64::from(new))
                .ok_or(OrderError::Exhausted)?,
            text,
        )?;
        let mut frames = Vec::new();
        if new {
            frames.extend(self.ensure_open_final_text_block()?.1);
        }
        for delta in deltas {
            frames.push(self.commit_preview(delta)?);
        }
        Ok(frames)
    }

    fn publish_call(
        &mut self,
        index: usize,
        id: String,
        name: String,
        input: serde_json::Value,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        self.check_block_slot(index)?;
        if id.is_empty() || self.pending_tool_calls.contains_key(&id) || !input.is_object() {
            return Err(OrderError::Correlation);
        }
        let encoded = serde_json::to_string(&input).map_err(|_| OrderError::InvalidFrame)?;
        if encoded.len() > MAX_ARGUMENT_BYTES {
            return Err(OrderError::InvalidFrame);
        }
        let split = encoded.len() > TEXT_BYTES;
        self.reserve(2 + if split { parts(&encoded).count() } else { 0 })?;
        let runtime_id = self.upcoming_tool_call_id()?;
        let initial = if split {
            serde_json::json!({})
        } else {
            input.clone()
        };
        // A failed start must not consume the preceding text close. Validate
        // every escaped delta at its actual position before allocating either.
        let mut deltas = Vec::new();
        if self.open_final_text_block.is_some() || split {
            let start = self.preview_at(
                self.after_close()?,
                RuntimeSignal::ToolCallStarted {
                    tool_call_id: runtime_id.clone(),
                    tool_name: name.clone(),
                    arguments: initial.clone(),
                    status: ToolStatus::Pending,
                    started_at: UtcTimestamp::now().wire_millis(),
                },
                None,
                None,
                None,
            )?;
            if split {
                let mut seq = start.seq;
                for part in parts(&encoded) {
                    seq = seq.checked_add(1).ok_or(OrderError::Exhausted)?;
                    deltas.push(self.preview_at(
                        seq,
                        RuntimeSignal::ToolCallArgumentsDelta {
                            tool_call_id: runtime_id.clone(),
                            tool_name: Some(name.clone()),
                            delta: part.into(),
                            status: ToolStatus::Pending,
                            arguments: None,
                            invalid_json: false,
                        },
                        None,
                        Some(start.frame_id.clone()),
                        None,
                    )?);
                }
            }
        }
        let mut frames = self.close_open_final_text_block()?;
        frames.push(self.record_tool_call(id.clone(), name, initial)?);
        if split {
            self.pending_tool_calls
                .get_mut(&id)
                .ok_or(OrderError::Correlation)?
                .arguments = input;
            for frame in deltas {
                let frame = self.commit_preview(frame)?;
                if let RuntimeSignal::ToolCallArgumentsDelta { delta, .. } = &frame.signal {
                    self.accumulate_tool_delta(&runtime_id, delta);
                }
                frames.push(frame);
            }
        }
        // A previous round may have padded this private slot. Its entry
        // cannot remain valid when the slot is repurposed for a call.
        self.published_blocks.remove(&index);
        self.public_tool_blocks.insert(index, runtime_id);
        Ok(frames)
    }
}
