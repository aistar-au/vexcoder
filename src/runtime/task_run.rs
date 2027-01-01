use super::json_handoff::{OrderError, RuntimeEnvelope, RuntimeSignal, turn_tokens_from_usage};
use super::{PulseOutcome, TaskDocument, TaskDocumentCondenser, TaskInfo};
use crate::api::stream::EnvelopeCursor;
use crate::state::PulseToolPolicy;
use crate::usage::PulseTokens;
use std::{collections::VecDeque, sync::Arc};

const LOG_BYTES: usize = 512 * 1024;
const LOG_ITEMS: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Position(u32, u64);

pub struct AcceptedFrame {
    envelope: RuntimeEnvelope,
    json: String,
    pub(crate) verdict: Option<Verdict>,
}

impl AcceptedFrame {
    pub(super) fn projected(
        &self,
        scope: Option<&crate::wire::scoped::Repository>,
    ) -> Option<Arc<Self>> {
        let mut envelope = self.envelope.clone();
        envelope.version = 2;
        let mut value = serde_json::to_value(&envelope).ok()?;
        if let Some(repo) = scope {
            value["signal"]["repository_scope"] = serde_json::to_value(repo).ok()?;
        }
        if let RuntimeSignal::ApprovalRequest {
            review: Some(review),
            ..
        } = &envelope.signal
        {
            value["signal"]["review"] = serde_json::to_value(review).ok()?;
        }
        if !crate::wire::scoped::VALID_ENVELOPE.is_valid(&value) {
            return None;
        }
        Some(Arc::new(Self {
            envelope,
            json: serde_json::to_string(&value).ok()?,
            verdict: self.verdict.clone(),
        }))
    }
    pub fn envelope(&self) -> &RuntimeEnvelope {
        &self.envelope
    }
    pub fn json(&self) -> &str {
        &self.json
    }
    fn position(&self) -> Position {
        Position(self.envelope().pulse, self.envelope().seq)
    }
}

// A checkpoint carries the order checks and the bounded suffix together.
// No client, approval channel or tool operator is available to the fold.
#[derive(Clone)]
pub(crate) struct Replay {
    doc: TaskDocument,
    cursor: EnvelopeCursor,
    log: VecDeque<Arc<AcceptedFrame>>,
    bytes: usize,
    end: EndState,
}

impl Replay {
    pub(crate) fn new(mut info: TaskInfo) -> Self {
        info.active_grants.clear();
        Self {
            doc: TaskDocumentCondenser.begin_task(info),
            cursor: Default::default(),
            log: Default::default(),
            bytes: 0,
            end: EndState::default(),
        }
    }
    pub(crate) fn document(&self) -> &TaskDocument {
        &self.doc
    }
    pub(crate) fn check(&self, e: &RuntimeEnvelope) -> Result<(), OrderError> {
        self.cursor
            .clone()
            .accept(e)
            .map_err(|_| OrderError::Correlation)
    }
    pub(crate) fn apply(
        &mut self,
        e: &RuntimeEnvelope,
    ) -> Result<Option<Arc<AcceptedFrame>>, OrderError> {
        let pos = Position(e.pulse, e.seq);
        if self.document().info.id != e.task_id {
            return Err(OrderError::Correlation);
        }
        let json = serde_json::to_string(e).map_err(|_| OrderError::InvalidFrame)?;
        if json.len() > crate::wire::MAX_FRAME_BYTES {
            return Err(OrderError::InvalidFrame);
        }
        if self.log.back().is_some_and(|f| f.position() >= pos) {
            return if self
                .log
                .iter()
                .any(|f| f.position() == pos && f.json() == json)
            {
                Ok(None)
            } else {
                Err(OrderError::Correlation)
            };
        }
        let value = serde_json::to_value(e).map_err(|_| OrderError::InvalidFrame)?;
        crate::wire::validate(&value).map_err(|_| OrderError::InvalidFrame)?;
        let at = e
            .emitted_at
            .parse::<jiff::Timestamp>()
            .map_err(|_| OrderError::InvalidFrame)?
            .as_millisecond()
            .max(0) as u64;
        self.cursor.accept(e).map_err(|_| OrderError::Correlation)?;
        let verdict = self.fold(&e.signal, at);
        let frame = Arc::new(AcceptedFrame {
            envelope: e.clone(),
            json,
            verdict,
        });
        self.bytes += frame.json.len();
        self.log.push_back(frame.clone());
        while self.log.len() > LOG_ITEMS || self.bytes > LOG_BYTES {
            self.bytes -= self.log.pop_front().unwrap().json.len();
        }
        Ok(Some(frame))
    }
    fn fold(&mut self, signal: &RuntimeSignal, at: u64) -> Option<Verdict> {
        let doc = &mut self.doc;
        let reducer = TaskDocumentCondenser;
        if let RuntimeSignal::PulseStart { input } = signal {
            doc.last_error = None;
            reducer.begin_turn(
                doc,
                input.clone().unwrap_or_default(),
                at,
                PulseToolPolicy::Default,
            );
        }
        let verdict = self.end.observe(signal);
        reducer.apply_at(doc, signal.clone(), at);
        if let Some(v) = &verdict {
            v.finish(doc, at);
        }
        verdict
    }
}

use super::delta_accumulator::{DEFAULT_EVICTION_THRESHOLD_BYTES, DeltaAccumulator};
use super::json_handoff::RuntimeEnvelopeNormalizer;

pub(crate) struct TaskRun {
    pub(crate) normalizer: RuntimeEnvelopeNormalizer,
}
impl TaskRun {
    pub(crate) fn new(
        task_id: String,
        peers: Arc<DeltaAccumulator>,
        output: super::delivery::Observer,
    ) -> Self {
        let mut normalizer = Self::with_peers(task_id, peers).normalizer;
        normalizer.output = Some(output);
        Self { normalizer }
    }
}
#[cfg(test)]
impl TaskRun {
    pub(crate) fn fixture(task: &str) -> Self {
        Self {
            normalizer: RuntimeEnvelopeNormalizer::new(task),
        }
    }
}

#[cfg(test)]
impl AcceptedFrame {
    // The schema inventory includes disconnected examples of every signal.
    pub(crate) fn example(envelope: RuntimeEnvelope) -> Arc<Self> {
        Arc::new(Self {
            json: serde_json::to_string(&envelope).unwrap(),
            envelope,
            verdict: None,
        })
    }
}

use super::TaskStatus;

/// v1 carries a finish across the error or limit signal and the matching end.
#[derive(Default, Clone)]
pub(crate) struct EndState {
    error: Option<(String, String)>,
    limit: bool,
    line: Option<String>,
    validated: bool,
    usage: PulseTokens,
}
#[derive(Clone)]
pub(crate) struct Verdict {
    pub(crate) status: TaskStatus,
    pub(crate) notice: Option<String>,
    pub(crate) tokens: PulseTokens,
    outcome: PulseOutcome,
}
impl Verdict {
    pub(crate) fn finish(&self, doc: &mut TaskDocument, at: u64) {
        TaskDocumentCondenser.finish_turn(doc, self.outcome.clone(), self.tokens, at);
        doc.info.status = self.status.clone();
    }
}
impl EndState {
    pub(crate) fn observe(&mut self, signal: &RuntimeSignal) -> Option<Verdict> {
        match signal {
            RuntimeSignal::PulseStart { .. } => *self = Self::default(),
            RuntimeSignal::TranscriptLine { line } => self.line = Some(line.clone()),
            RuntimeSignal::Error {
                code,
                message,
                recoverable: false,
            } => self.error = Some((code.clone(), message.clone())),
            RuntimeSignal::ValidationResult { passed, .. } => self.validated = *passed,
            RuntimeSignal::MaxTurnsReached { .. } => self.limit = true,
            RuntimeSignal::UsageUpdated { usage } => self.usage = turn_tokens_from_usage(usage),
            RuntimeSignal::PulseEnd { status, usage, .. } => {
                let status = match status.as_str() {
                    "cancelled" => TaskStatus::Cancelled,
                    _ if self.limit => TaskStatus::MaxTurnsReached,
                    "failed"
                        if self.error.as_ref().is_some_and(|(c, _)| {
                            c == super::json_handoff::VERIFICATION_NOT_RUN
                        }) =>
                    {
                        TaskStatus::FinishedUnverified
                    }
                    "completed" => TaskStatus::Completed,
                    _ => TaskStatus::Failed,
                };
                return Some(Verdict {
                    notice: self.notice(&status).map(String::from),
                    outcome: self.outcome(&status),
                    status,
                    tokens: usage.as_ref().map_or(self.usage, turn_tokens_from_usage),
                });
            }
            _ => {}
        }
        None
    }
    fn notice(&self, status: &TaskStatus) -> Option<&str> {
        match status {
            TaskStatus::MaxTurnsReached => self.line.as_deref(),
            TaskStatus::Completed if self.validated => Some("Validation passed. Exit 0."),
            TaskStatus::Failed | TaskStatus::FinishedUnverified => {
                self.error.as_ref().map(|(_, s)| s.as_str())
            }
            _ => None,
        }
    }
    fn outcome(&self, status: &TaskStatus) -> PulseOutcome {
        match status {
            TaskStatus::Cancelled => PulseOutcome::Cancelled,
            TaskStatus::MaxTurnsReached => PulseOutcome::MaxTurnsReached,
            TaskStatus::Completed | TaskStatus::FinishedUnverified => PulseOutcome::Completed,
            _ => PulseOutcome::Failed {
                message: self.notice(status).unwrap_or_default().into(),
            },
        }
    }
}

use super::json_handoff::{
    PulseEndContext, VERIFICATION_NOT_RUN, ValidationOutputEnvelope, token_usage_from_turn_tokens,
};
use super::{EditLoopOutcome, UiUpdate};
impl TaskRun {
    fn with_peers(id: String, peers: Arc<DeltaAccumulator>) -> Self {
        Self {
            normalizer: RuntimeEnvelopeNormalizer::new_with_delta_accumulator(id, peers),
        }
    }

    pub(crate) fn local(id: String) -> Self {
        Self::with_peers(
            id,
            Arc::new(DeltaAccumulator::new(DEFAULT_EVICTION_THRESHOLD_BYTES)),
        )
    }

    pub(crate) fn begin(&mut self, pulse: u32, input: String) -> Result<(), OrderError> {
        self.normalizer.start_pulse(pulse, Some(input))?;
        Ok(())
    }

    pub(crate) fn drain(&mut self) -> Vec<Arc<AcceptedFrame>> {
        std::mem::take(&mut self.normalizer.local)
    }

    pub(crate) fn ingest(
        &mut self,
        update: UiUpdate,
        tokens: PulseTokens,
    ) -> Result<Vec<RuntimeEnvelope>, OrderError> {
        let end = PulseEndContext {
            usage: token_usage_from_turn_tokens(tokens),
            ..Default::default()
        };
        let writer = &mut self.normalizer;
        match update {
            UiUpdate::EditLoopComplete {
                outcome,
                last_validation_result,
            } => {
                let mut frames = Vec::new();
                if let Some(result) = last_validation_result {
                    // Publish the check and exit code. Command logs stay private.
                    let outputs = result
                        .outputs
                        .into_iter()
                        .map(|o| ValidationOutputEnvelope {
                            label: o.label,
                            exit_code: o.exit_code,
                            stdout_tail: String::new(),
                            stderr_tail: String::new(),
                        })
                        .collect();
                    frames.push(writer.emit_signal(RuntimeSignal::ValidationResult {
                        passed: result.passed,
                        outputs,
                    })?);
                }
                let ending = match outcome {
                    EditLoopOutcome::Success { .. } => {
                        writer.normalize_ui_update(&UiUpdate::PulseComplete, Some(end))
                    }
                    EditLoopOutcome::FinishedUnverified => writer.emit_error(
                        VERIFICATION_NOT_RUN.into(),
                        super::edit_loop::UNVERIFIED_NOTICE.into(),
                        false,
                        end,
                    ),
                    EditLoopOutcome::ApprovalDenied => writer.emit_error(
                        "approval_denied".into(),
                        "Edit approval denied.".into(),
                        false,
                        end,
                    ),
                    EditLoopOutcome::RepeatedFailure { notice } => {
                        writer.emit_error("verification_failed".into(), notice, false, end)
                    }
                    EditLoopOutcome::Cancelled => writer.emit_cancelled(end),
                    EditLoopOutcome::MaxTurnsReached { limit, last_error } => {
                        frames.extend(writer.publish_update(UiUpdate::TranscriptLine(
                            limit.notice(last_error.as_deref()),
                        ))?);
                        writer.emit_max_turns_reached(limit.count(), end)
                    }
                }?;
                frames.extend(ending);
                Ok(frames)
            }
            UiUpdate::PulseComplete
            | UiUpdate::PulseCancelled
            | UiUpdate::PulseLimitReached { .. }
            | UiUpdate::Error(_)
            | UiUpdate::StreamError { .. } => writer.normalize_ui_update(&update, Some(end)),
            other => writer.publish_update(other),
        }
    }
}
