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

pub(crate) struct AcceptedFrame {
    envelope: RuntimeEnvelope,
    json: String,
}

impl AcceptedFrame {
    pub(crate) fn envelope(&self) -> &RuntimeEnvelope {
        &self.envelope
    }
    pub(crate) fn json(&self) -> &str {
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
    usage: PulseTokens,
    limit: bool,
}

impl Replay {
    pub(crate) fn new(mut info: TaskInfo) -> Self {
        info.active_grants.clear();
        Self {
            doc: TaskDocumentCondenser.begin_task(info),
            cursor: Default::default(),
            log: Default::default(),
            bytes: 0,
            usage: Default::default(),
            limit: false,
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
        self.fold(&e.signal, at);
        let frame = Arc::new(AcceptedFrame {
            envelope: e.clone(),
            json,
        });
        self.bytes += frame.json.len();
        self.log.push_back(frame.clone());
        while self.log.len() > LOG_ITEMS || self.bytes > LOG_BYTES {
            self.bytes -= self.log.pop_front().unwrap().json.len();
        }
        Ok(Some(frame))
    }
    fn fold(&mut self, signal: &RuntimeSignal, at: u64) {
        let doc = &mut self.doc;
        let reducer = TaskDocumentCondenser;
        match signal {
            RuntimeSignal::PulseStart { input } => {
                self.usage = PulseTokens::default();
                self.limit = false;
                doc.last_error = None;
                reducer.begin_turn(
                    doc,
                    input.clone().unwrap_or_default(),
                    at,
                    PulseToolPolicy::Default,
                );
                return;
            }
            RuntimeSignal::UsageUpdated { usage } => self.usage = turn_tokens_from_usage(usage),
            RuntimeSignal::MaxTurnsReached { .. } => self.limit = true,
            _ => {}
        }
        reducer.apply_at(doc, signal.clone(), at);
        if let RuntimeSignal::PulseEnd { status, usage, .. } = signal {
            let outcome = match status.as_str() {
                "cancelled" => PulseOutcome::Cancelled,
                _ if self.limit => PulseOutcome::MaxTurnsReached,
                "completed" => PulseOutcome::Completed,
                _ => PulseOutcome::Failed {
                    message: doc
                        .last_error
                        .as_ref()
                        .map(|e| e.message.clone())
                        .unwrap_or_default(),
                },
            };
            reducer.finish_turn(
                doc,
                outcome,
                usage
                    .as_ref()
                    .map(turn_tokens_from_usage)
                    .unwrap_or(self.usage),
                at,
            );
        }
    }
}

use super::delta_accumulator::DeltaAccumulator;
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
        let mut normalizer = RuntimeEnvelopeNormalizer::new_with_delta_accumulator(task_id, peers);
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
        })
    }
}
