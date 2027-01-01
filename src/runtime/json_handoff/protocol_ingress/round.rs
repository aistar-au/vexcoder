use super::super::{RecoveryDecision, RetryScope, UsedRecoveries};
use super::*;

impl super::super::CallRecovery {
    pub(crate) fn interrupted_edit(&self) -> Option<Option<&(String, String)>> {
        match self {
            Self::Cut { edit: true, rename } => Some(rename.as_ref()),
            _ => None,
        }
    }

    fn retry_scope(&self) -> RetryScope {
        match self {
            Self::TextLimit => RetryScope::Task,
            Self::BrokenWritten | Self::Cut { .. } => RetryScope::Turn,
        }
    }

    pub(crate) fn recover(
        self,
        turn: &mut UsedRecoveries,
        task: Option<&mut UsedRecoveries>,
    ) -> RecoveryDecision {
        let used = match self.retry_scope() {
            RetryScope::Turn => turn,
            RetryScope::Task => match task {
                Some(used) => used,
                None => return RecoveryDecision::Unavailable,
            },
        };
        if used.insert(std::mem::discriminant(&self)) {
            return RecoveryDecision::Retry {
                requests_edit: matches!(self, Self::TextLimit),
                prompt: self.prompt(),
            };
        }
        RecoveryDecision::Exhausted(match self {
            Self::TextLimit => {
                "The reply was cut at the output limit twice. The task is incomplete."
            }
            Self::BrokenWritten => {
                "The written tool call was invalid again. Check the server's chat template for this model."
            }
            Self::Cut { .. } => "The output limit interrupted another call. No call ran.",
        })
    }

    pub(crate) fn prompt(self) -> &'static str {
        match self {
            Self::TextLimit => {
                "The reply was cut at the output limit. No edit was made. Make the edit now with edit_file or apply_patch. Omit the explanation."
            }
            Self::BrokenWritten => {
                "That tool call was incomplete or not valid, so it did not run. Send it again."
            }
            Self::Cut { .. } => {
                "The output limit cut the tool call before it ran. Send a complete, smaller call."
            }
        }
    }
}

impl RoundFacts {
    fn candidates(&mut self, protocol: ModelProtocol) -> Result<Vec<Candidate>, Fault> {
        if let Some(fault) = self.failure {
            return Err(fault);
        }
        if self.calls.has_candidates() && self.unsupported_choice {
            return Err(Fault::Index);
        }
        // At a frame boundary the absent reply stop is a transport failure,
        // even if the last argument fragment happens to be valid JSON.
        // Only a completed reply can establish that an argument is missing.
        if (self.calls.has_candidates() && !self.answer_ended)
            || (self.calls.has_repeated_start() && !self.tool_stop)
        {
            return Err(Fault::Incomplete);
        }
        let mut candidates = std::mem::take(&mut self.calls).select(protocol)?;
        if let Some(CallOrigin::Written { text, .. }) =
            candidates.last_mut().map(|call| &mut call.origin)
        {
            text.push_str(&self.pending_written_text);
        }
        if candidates.is_empty() && self.reasoning && !self.visible {
            return Err(Fault::NoAnswer);
        }
        Ok(candidates)
    }

    pub(super) fn stop(&mut self, reason: &str, protocol: ModelProtocol) {
        self.answer_ended = true;
        self.tool_stop = reason == "tool_use";
        let fault = match (protocol, reason) {
            (ModelProtocol::MessagesV1, "tool_use" | "end_turn" | "stop_sequence")
            | (ModelProtocol::ChatCompat, "tool_calls" | "stop") => return,
            (ModelProtocol::MessagesV1, "max_tokens") | (ModelProtocol::ChatCompat, "length")
                if self.calls.has_native() =>
            {
                Fault::Cut
            }
            (ModelProtocol::MessagesV1, "max_tokens") | (ModelProtocol::ChatCompat, "length") => {
                Fault::TextLimit
            }
            _ => Fault::Incomplete,
        };
        self.failure.get_or_insert(fault);
    }
}

impl<Source> FrameBuilder<Source> {
    pub(super) fn protocol_start(&mut self, protocol: ModelProtocol) -> Frames {
        if let Some(active) = self.protocol_ingress.protocol {
            if active != protocol {
                return Err(OrderError::Correlation);
            }
            return Ok(Vec::new());
        }
        let start = self.start_pulse(1, None)?;
        self.protocol_ingress.protocol = Some(protocol);
        Ok(vec![start])
    }

    pub(crate) fn finish_protocol_ingress_turn(&mut self) -> Frames {
        let Some(protocol) = self.protocol_ingress.protocol else {
            return Ok(Vec::new());
        };
        let mut envelopes = Vec::new();
        // Text can end at the round boundary. Messages calls must have
        // received their own stop; EOF must not close a missing argument.
        for (index, block) in std::mem::take(&mut self.protocol_ingress.blocks) {
            if let Block::Text(mut normaliser) = block {
                envelopes.extend(self.close_text(index, &mut normaliser)?);
            } else if matches!(block, Block::Tool) && self.protocol_ingress.answer_ended {
                self.protocol_ingress
                    .failure
                    .get_or_insert(Fault::Arguments);
            }
        }

        match self.protocol_ingress.candidates(protocol) {
            Ok(candidates) => {
                self.reserve(
                    candidates
                        .len()
                        .checked_mul(4)
                        .ok_or(OrderError::Exhausted)?,
                )?;
                for candidate in candidates {
                    envelopes.extend(self.release_call(candidate)?);
                }
            }
            Err(fault) => {
                envelopes.push(self.provider_fault(fault)?);
                self.protocol_ingress = RoundFacts::default();
                return Ok(envelopes);
            }
        }

        let usage = self.protocol_ingress.usage.take();
        if let Some(usage) = &usage {
            let input = usage.whole_input(protocol).unwrap_or(u64::MAX);
            crate::observability::set_span_attributes(
                &tracing::Span::current(),
                [
                    KeyValue::new(
                        semconv::GEN_AI_USAGE_INPUT_TOKENS,
                        i64::try_from(input).unwrap_or(i64::MAX),
                    ),
                    KeyValue::new(
                        semconv::GEN_AI_USAGE_OUTPUT_TOKENS,
                        i64::try_from(usage.output).unwrap_or(i64::MAX),
                    ),
                ],
            );
        }
        envelopes.extend(self.normalize_ui_update(
            &UiUpdate::PulseComplete,
            Some(PulseEndContext {
                usage,
                changed_files: Vec::new(),
            }),
        )?);
        self.protocol_ingress = RoundFacts::default();
        Ok(envelopes)
    }

    fn release_call(&mut self, candidate: Candidate) -> Frames {
        let Candidate {
            index,
            name,
            input,
            origin,
        } = candidate;
        let id = match &origin {
            CallOrigin::Native { id } | CallOrigin::RejectedNative { id } => id.clone(),
            CallOrigin::Written { .. } => format!("written_{index}"),
        };
        crate::observability::set_span_attributes(
            &tracing::Span::current(),
            [
                KeyValue::new(semconv::GEN_AI_TOOL_NAME, name.clone()),
                KeyValue::new(semconv::GEN_AI_TOOL_CALL_ID, id.clone()),
            ],
        );
        let block = StreamBlock::ToolCall {
            id,
            name,
            input,
            status: ToolStatus::Pending,
        };
        let mut frames =
            self.normalize_ui_update(&UiUpdate::StreamBlockStart { index, block }, None)?;
        let call = frames
            .iter_mut()
            .find(|frame| matches!(frame.signal, RuntimeSignal::ToolCallStarted { .. }))
            .ok_or(OrderError::Correlation)?;
        call.call_origin = Some(origin);
        frames.extend(self.normalize_ui_update(&UiUpdate::StreamBlockComplete { index }, None)?);
        Ok(frames)
    }

    pub(super) fn text_start(&mut self, index: usize, text: &str) -> Frames {
        let mut normaliser = StreamTextNormaliser::default();
        let start = UiUpdate::StreamBlockStart {
            index,
            block: StreamBlock::FinalText {
                content: String::new(),
            },
        };
        let mut frames = self.normalize_ui_update(&start, None)?;
        frames.extend(self.emit_chunks(index, normaliser.normalise(text))?);
        self.protocol_ingress
            .blocks
            .insert(index, Block::Text(normaliser));
        Ok(frames)
    }

    pub(super) fn close_text(
        &mut self,
        index: usize,
        normaliser: &mut StreamTextNormaliser,
    ) -> Frames {
        let mut frames = self.emit_chunks(index, normaliser.finish())?;
        frames.extend(self.normalize_ui_update(&UiUpdate::StreamBlockComplete { index }, None)?);
        Ok(frames)
    }

    pub(super) fn emit_chunks(&mut self, index: usize, chunks: Vec<NormalisedChunk>) -> Frames {
        let mut frames = Vec::new();
        for chunk in chunks {
            match chunk {
                NormalisedChunk::Text(delta) => {
                    self.protocol_ingress.visible |= !delta.trim().is_empty();
                    self.protocol_ingress.pending_written_text.push_str(&delta);
                    frames.extend(
                        self.normalize_ui_update(
                            &UiUpdate::StreamBlockDelta { index, delta },
                            None,
                        )?,
                    );
                }
                NormalisedChunk::Reasoning => self.protocol_ingress.reasoning = true,
                NormalisedChunk::BrokenCall => {
                    self.protocol_ingress.calls.written_fault = Some(Fault::BrokenText)
                }
                NormalisedChunk::TooLarge => {
                    self.protocol_ingress.calls.written_fault = Some(Fault::Oversized)
                }
                NormalisedChunk::TaggedToolCall {
                    name,
                    input,
                    source,
                    text,
                } => {
                    // Keep original order without copying the entire answer for each call.
                    let pending = &mut self.protocol_ingress.pending_written_text;
                    pending.push_str(&text);
                    let text = std::mem::take(pending);
                    let written = &mut self.protocol_ingress.calls.written;
                    written.push(Candidate {
                        index: MAX_TOOL_CALL_INDEX + 1 + written.len(),
                        name,
                        input,
                        origin: CallOrigin::Written { source, text },
                    });
                }
            }
        }
        Ok(frames)
    }
}
