//! What the model was sent, and every change of it. The history only grows. Each place that changes
//! what is already in it goes through `rewrite_history` with its cause and with the messages that it
//! may touch. Anything else that changed is an error of this program.
use super::ConversationManager;
use crate::types::{ApiMessage, Content, ContentBlock};
use std::ops::Range;
use xxhash_rust::xxh3::xxh3_128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RewriteCause {
    /// The user switched compaction on.
    Compaction,
    /// The request had to fit.
    BudgetPrune,
    /// Remove a refused rename from the model's history.
    RefusedRename,
    /// Nobody declared it.
    Unexpected,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rewrite {
    pub(super) cause: RewriteCause,
    /// Messages before and after, and the digest of all of them.
    pub(super) messages: (usize, usize),
    pub(super) digests: (String, String),
    /// The calls whose results are gone or shorter.
    pub(super) calls: Vec<String>,
}

#[derive(Debug, Default)]
pub(super) struct PromptLog {
    pub(super) window_cuts: usize,
    pub(super) result_lists: std::collections::HashMap<String, String>,
    pub(super) question_list: Option<String>,
    pub(super) compactions: usize,
    /// The messages as the last rewrite or request left them. Since then more may have come.
    known: Vec<u128>,
    /// Since the last request.
    rewrites: Vec<Rewrite>,
}

fn digests(messages: &[ApiMessage]) -> Vec<u128> {
    let one = |message| serde_json::to_vec(message).map_or(0, |bytes| xxh3_128(&bytes));
    messages.iter().map(one).collect()
}

fn together(digests: &[u128]) -> String {
    let bytes: Vec<u8> = digests.iter().flat_map(|one| one.to_le_bytes()).collect();
    format!("{:032x}", xxh3_128(&bytes))
}

/// The results in these messages, by call. Results of the text protocol have no call.
fn results(messages: &[ApiMessage]) -> Vec<(String, u128)> {
    let blocks = messages
        .iter()
        .filter_map(|message| match &message.content {
            Content::Blocks(blocks) => Some(blocks),
            Content::Text(_) => None,
        });
    let mut found = Vec::new();
    for block in blocks.flatten() {
        if let ContentBlock::ToolResult {
            tool_use_id,
            content,
            ..
        } = block
        {
            found.push((tool_use_id.clone(), xxh3_128(content.as_bytes())));
        }
    }
    found
}

impl PromptLog {
    fn add(&mut self, cause: RewriteCause, before: &[u128], after: &[u128], calls: Vec<String>) {
        if cause == RewriteCause::Unexpected {
            tracing::error!(target: "vex::prompt", "the history changed and nothing declared it");
        }
        let messages = (before.len(), after.len());
        let digests = (together(before), together(after));
        self.rewrites.push(Rewrite {
            cause,
            messages,
            digests,
            calls,
        });
    }

    /// False after a change that nobody declared.
    fn check_growth(&mut self, now: &[u128]) -> bool {
        let grown = now.starts_with(&self.known);
        if !grown {
            let known = std::mem::take(&mut self.known);
            self.add(RewriteCause::Unexpected, &known, now, Vec::new());
        }
        grown
    }
}

impl ConversationManager {
    /// Runs `act`, which may change these messages and no others.
    pub(super) fn rewrite_history<T>(
        &mut self,
        cause: RewriteCause,
        may_change: Range<usize>,
        act: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = digests(&self.api_messages);
        if !self.prompt_log.check_growth(&before) {
            self.follow_history();
        }
        let mut gone = results(&self.api_messages);
        let out = act(self);
        let after = digests(&self.api_messages);
        self.prompt_log.known.clone_from(&after);
        if before == after {
            return out;
        }
        let now = results(&self.api_messages);
        gone.retain(|result| !now.contains(result));
        let calls: Vec<String> = gone.into_iter().map(|(id, _)| id).collect();
        let (start, tail) = (
            may_change.start,
            before.len().saturating_sub(may_change.end),
        );
        let kept = after.len() >= start + tail
            && before[..start.min(before.len())] == after[..start]
            && before[before.len() - tail..] == after[after.len() - tail..];
        let cause = if kept {
            cause
        } else {
            RewriteCause::Unexpected
        };
        self.prompt_log.add(cause, &before, &after, calls);
        self.follow_history();
        out
    }

    /// Everything that changed since the last request. Called once for each request.
    pub(super) fn rewrites_before_sending(&mut self) -> Vec<Rewrite> {
        let now = digests(&self.api_messages);
        if !self.prompt_log.check_growth(&now) {
            self.follow_history();
        }
        self.prompt_log.known = now;
        let rewrites = std::mem::take(&mut self.prompt_log.rewrites);
        #[cfg(test)]
        for one in &rewrites {
            assert_ne!(one.cause, RewriteCause::Unexpected, "{one:?}");
        }
        rewrites
    }
}
