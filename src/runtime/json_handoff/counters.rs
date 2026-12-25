//! What a server said about the prompt of one attempt, before it becomes totals. A count that did
//! not come stays unknown. A zero that came is a zero.
use crate::types::{ApiUsage, StreamPromptProgress, StreamTimings};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Route {
    Chat,
    Messages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CacheSource {
    Usage,
    Timings,
    Progress,
}

/// The last value of each field. A later report without a field keeps the earlier one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Counters {
    pub(crate) route: Option<Route>,
    /// Chat: the whole prompt. Messages: what is in neither cache counter.
    pub(crate) input: Option<u64>,
    pub(crate) output: Option<u64>,
    pub(crate) cached_tokens: Option<u64>,
    pub(crate) cache_read: Option<u64>,
    pub(crate) cache_creation: Option<u64>,
    pub(crate) timings_cache: Option<u64>,
    pub(crate) timings_prompt: Option<u64>,
    pub(crate) progress_cache: Option<u64>,
    pub(crate) progress_total: Option<u64>,
    /// Frames that could not be read. A count may have been in them.
    pub(crate) invalid_frames: u32,
}

fn keep_newest(old: &mut Option<u64>, new: Option<u64>) {
    *old = new.or(*old);
}

impl Counters {
    pub(super) fn usage(&mut self, route: Route, usage: &ApiUsage) {
        self.route = Some(route);
        keep_newest(&mut self.input, usage.input_tokens);
        keep_newest(&mut self.output, usage.output_tokens);
        keep_newest(&mut self.cache_read, usage.cache_read_input_tokens);
        keep_newest(&mut self.cache_creation, usage.cache_creation_input_tokens);
        let details = usage.prompt_tokens_details.as_ref();
        keep_newest(
            &mut self.cached_tokens,
            details.and_then(|details| details.cached_tokens),
        );
    }

    pub(super) fn timings(&mut self, timings: &StreamTimings) {
        keep_newest(&mut self.timings_cache, timings.cache_n);
        keep_newest(&mut self.timings_prompt, timings.prompt_n);
    }

    pub(super) fn progress(&mut self, progress: &StreamPromptProgress) {
        keep_newest(&mut self.progress_cache, progress.cache);
        keep_newest(&mut self.progress_total, progress.total);
    }

    /// All tokens of the prompt, or nothing when the server did not say.
    pub(crate) fn whole_input(&self) -> Option<u64> {
        match self.route? {
            Route::Chat => self.input,
            Route::Messages => self
                .input?
                .checked_add(self.cache_read.unwrap_or(0))?
                .checked_add(self.cache_creation.unwrap_or(0)),
        }
    }

    /// Tokens that were used again. `local`: the server speaks the checked local dialect, so its
    /// timings and its progress count too when the usage says nothing.
    pub(crate) fn cached(&self, local: bool) -> Option<(u64, CacheSource)> {
        let usage = match self.route {
            Some(Route::Messages) => return self.cache_read.map(|n| (n, CacheSource::Usage)),
            _ => self.cached_tokens.or(self.cache_read),
        };
        let more = |n: Option<u64>, source| n.filter(|_| local).map(|n| (n, source));
        usage
            .map(|n| (n, CacheSource::Usage))
            .or_else(|| more(self.timings_cache, CacheSource::Timings))
            .or_else(|| more(self.progress_cache, CacheSource::Progress))
    }

    /// Why the counts of this attempt must not go into a claim about speed. The attempt itself
    /// stays in the record.
    pub(crate) fn problems(&self, local: bool) -> Vec<&'static str> {
        let whole = self.whole_input();
        let cached = self.cached(local).map(|(n, _)| n);
        let differ = |one: Option<u64>, other: Option<u64>| matches!((one, other), (Some(a), Some(b)) if a != b);
        let timed = self
            .timings_cache
            .zip(self.timings_prompt)
            .and_then(|(cache, new)| cache.checked_add(new));
        let missing = self.input.is_none();
        [
            (missing, "input_missing"),
            (!missing && whole.is_none(), "input_too_large"),
            (cached.is_none(), "cache_missing"),
            (cached > whole && whole.is_some(), "cache_exceeds_input"),
            (
                differ(cached, self.timings_cache),
                "cache_differs_from_timings",
            ),
            (differ(whole, timed), "input_differs_from_timings"),
            (self.invalid_frames > 0, "invalid_frame"),
        ]
        .into_iter()
        .filter_map(|(is, name)| is.then_some(name))
        .collect()
    }
}
