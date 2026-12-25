//! A private record of the requests behind one answer, for the debug log and for tests. It holds
//! counts and digests, no text and no secret. A request that is sent again is an attempt of its own.
use super::client::projection::Projection;
use super::logging::{debug_payload_enabled, emit_log_value};
use crate::runtime::json_handoff::counters::Counters;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Debug, Clone, Default)]
pub(crate) struct Attempt {
    pub(crate) request_id: String,
    pub(crate) protocol: &'static str,
    pub(crate) local: bool,
    pub(crate) counters: Counters,
    pub(crate) outcome: Option<&'static str>,
}

impl Attempt {
    pub(crate) fn row(&self) -> Value {
        let counters = &self.counters;
        let (cached, source) = counters.cached(self.local).unzip();
        let whole = counters.whole_input();
        let problems = counters.problems(self.local);
        json!({
            "request_id": self.request_id,
            "protocol": self.protocol,
            "whole_input": whole,
            "cache_read": cached,
            "cache_creation": counters.cache_creation,
            "fresh_input": whole.zip(cached).and_then(|(whole, cached)| whole.checked_sub(cached)),
            "output": counters.output,
            "cache_source": source,
            "raw": counters,
            "excluded_from_claims": problems,
            "outcome": self.outcome.unwrap_or("pending"),
        })
    }
}

/// Filled in by the stream while the answer comes. With the debug log on, the last owner writes the
/// rows, so an answer that was cancelled or failed has its rows too.
#[derive(Debug, Clone, Default)]
pub(crate) struct Attempts(Arc<Mutex<Record>>);

#[derive(Debug, Default)]
struct Record {
    /// Of which task, pulse and round.
    place: Value,
    earlier: Option<Arc<Projection>>,
    prompt: Option<Arc<Projection>>,
    attempts: Vec<Attempt>,
}

impl Record {
    fn rows(&self) -> Vec<Value> {
        let place = self.place.as_object();
        let rows = self.attempts.iter().enumerate().map(|(at, attempt)| {
            let mut row = attempt.row();
            row["attempt"] = json!(at + 1);
            if let Some(prompt) = &self.prompt {
                row["projected_prompt_xxh3"] = json!(prompt.digest());
                row["projected_prompt_bytes"] = json!(prompt.len());
                // Only the server knows its tokens. Equal bytes do not prove equal tokens.
                row["rendered_prompt"] = json!("unmeasured");
            }
            if let (Some(prompt), Some(earlier)) = (&self.prompt, &self.earlier) {
                let common = prompt.common_with(earlier);
                row["protected_bytes"] = json!(earlier.len());
                row["common_bytes"] = json!(common.bytes);
                row["first_change"] = json!(common.first_change);
            }
            for (name, value) in place.into_iter().flatten() {
                row[name] = value.clone();
            }
            row
        });
        rows.collect()
    }
}

impl Drop for Record {
    fn drop(&mut self) {
        if !self.attempts.is_empty() && debug_payload_enabled() {
            for mut row in self.rows() {
                row["operation"] = json!("api.attempt");
                emit_log_value(&row);
            }
        }
    }
}

impl Attempts {
    /// `earlier`: what was sent before in this conversation.
    pub(crate) fn at(place: Value, earlier: Option<Arc<Projection>>) -> Self {
        Self(Arc::new(Mutex::new(Record {
            place,
            earlier,
            prompt: None,
            attempts: Vec::new(),
        })))
    }

    /// Adds to every row.
    pub(crate) fn note(&self, name: &str, value: Value) {
        self.with(|record| {
            if !record.place.is_object() {
                record.place = json!({});
            }
            record.place[name] = value;
        });
    }

    pub(crate) fn prompt(&self, prompt: Projection) {
        self.with(|record| record.prompt = Some(Arc::new(prompt)));
    }

    pub(crate) fn sent(&self) -> Option<Arc<Projection>> {
        self.with(|record| record.prompt.clone())
    }

    pub(crate) fn begin(&self, attempt: Attempt) {
        self.with(|record| record.attempts.push(attempt));
    }

    pub(crate) fn update(&self, counters: Counters) {
        self.last(|attempt| attempt.counters = counters);
    }

    pub(crate) fn end(&self, outcome: &'static str) {
        self.last(|attempt| attempt.outcome = Some(outcome));
    }

    fn last(&self, act: impl FnOnce(&mut Attempt)) {
        self.with(|record| {
            record.attempts.last_mut().map(act);
        });
    }

    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<Value> {
        self.with(|record| record.rows())
    }

    fn with<T>(&self, act: impl FnOnce(&mut Record) -> T) -> T {
        act(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
