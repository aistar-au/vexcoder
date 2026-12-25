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
    /// What was sent, and every change of the history since the request before it.
    pub(crate) prompt: Option<Arc<Projection>>,
    pub(crate) rewrites: Value,
    /// The calls whose results the request had.
    pub(crate) delivered: Vec<String>,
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
    /// Of the attempt that begins next.
    prompt: Option<Arc<Projection>>,
    delivered: Vec<String>,
    rewrites: Value,
    attempts: Vec<Attempt>,
}

impl Record {
    fn rows(&self) -> Vec<Value> {
        let place = self.place.as_object();
        let rows = self.attempts.iter().enumerate().map(|(at, attempt)| {
            let mut row = attempt.row();
            row["attempt"] = json!(at + 1);
            row["rewrites"] = attempt.rewrites.clone();
            row["delivered_call_ids"] = json!(attempt.delivered);
            if let Some(prompt) = &attempt.prompt {
                row["projected_prompt_xxh3"] = json!(prompt.digest());
                row["projected_prompt_bytes"] = json!(prompt.len());
                // Only the server knows its tokens. Equal bytes do not prove equal tokens.
                row["rendered_prompt"] = json!("unmeasured");
            }
            if let (Some(prompt), Some(earlier)) = (&attempt.prompt, &self.earlier) {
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
            delivered: Vec::new(),
            rewrites: json!([]),
            attempts: Vec::new(),
        })))
    }

    /// The changes since the last request, for the attempt that begins next.
    pub(crate) fn rewrites(&self, rewrites: Value) {
        self.with(|record| record.rewrites = rewrites);
    }

    pub(crate) fn prompt(&self, prompt: Projection, delivered: Vec<String>) {
        self.with(|record| {
            record.prompt = Some(Arc::new(prompt));
            record.delivered = delivered;
        });
    }

    pub(crate) fn sent(&self) -> Option<Arc<Projection>> {
        self.with(|record| record.prompt.clone())
    }

    pub(crate) fn begin(&self, attempt: Attempt) {
        self.with(|record| {
            let prompt = record.prompt.clone();
            let rewrites = std::mem::replace(&mut record.rewrites, json!([]));
            record.attempts.push(Attempt {
                prompt,
                rewrites,
                delivered: record.delivered.clone(),
                ..attempt
            });
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The first request was refused, and the second one has another history.
    #[test]
    fn each_attempt_keeps_what_was_sent_with_it() {
        let prompt = |text: &str| {
            let payload = json!({ "messages": [{ "role": "user", "content": text }] });
            Projection::of("messages", &payload)
        };
        let attempts = Attempts::default();
        for (text, rewrites) in [("a long text", json!(["one"])), ("short", json!(["two"]))] {
            attempts.rewrites(rewrites);
            attempts.prompt(prompt(text), vec![text.to_string()]);
            attempts.begin(Attempt::default());
        }
        // The same prompt once more, without streaming.
        attempts.begin(Attempt::default());
        let rows = attempts.rows();
        let field = |name: &str| rows.iter().map(|row| row[name].clone()).collect::<Vec<_>>();
        assert_eq!(
            field("rewrites"),
            [json!(["one"]), json!(["two"]), json!([])]
        );
        assert_eq!(
            field("delivered_call_ids"),
            [json!(["a long text"]), json!(["short"]), json!(["short"])]
        );
        let sent = field("projected_prompt_xxh3");
        assert!(sent[0] != sent[1] && sent[1] == sent[2], "{sent:?}");
        assert_eq!(sent[1], json!(prompt("short").digest()));
    }
}
