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
    /// Drop the failed rounds of a task that is tried again.
    Retry,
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

impl RewriteCause {
    fn name(self) -> &'static str {
        match self {
            Self::Compaction => "compaction",
            Self::BudgetPrune => "budget_prune",
            Self::RefusedRename => "refused_rename",
            Self::Retry => "retry",
            Self::Unexpected => "unexpected",
        }
    }
}

/// Changes that no receipt names yet. Only the newest are held.
const UNRECEIPTED: usize = 64;

#[derive(Debug)]
pub(super) struct Feedback {
    pub(super) text: String,
    pub(super) sources: Vec<u64>,
}

#[derive(Debug, Default)]
pub(super) struct PromptLog {
    pub(super) window_cuts: usize,
    pub(super) result_lists: std::collections::HashMap<String, Feedback>,
    pub(super) question_list: Option<Feedback>,
    pub(super) compactions: usize,
    /// The messages as the last rewrite or request left them. Since then more may have come.
    known: Vec<u128>,
    /// Since the last request.
    rewrites: Vec<Rewrite>,
    unreceipted: std::collections::VecDeque<Rewrite>,
    /// Dropped from `unreceipted` since the last receipt.
    omitted: u64,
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
        let rewrite = Rewrite {
            cause,
            messages,
            digests,
            calls,
        };
        self.note(rewrite.clone());
        self.rewrites.push(rewrite);
    }

    fn note(&mut self, rewrite: Rewrite) {
        if self.unreceipted.len() == UNRECEIPTED {
            self.unreceipted.pop_front();
            self.omitted += 1;
        }
        self.unreceipted.push_back(rewrite);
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

    /// Runs a cut that is made outside admission and names it in the next receipt. Nothing else
    /// follows from it, so what is cut stays as it was.
    pub(super) fn noted_cut<T>(
        &mut self,
        cause: RewriteCause,
        act: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = digests(&self.api_messages);
        let mut gone = results(&self.api_messages);
        let out = act(self);
        let after = digests(&self.api_messages);
        if before == after {
            return out;
        }
        let now = results(&self.api_messages);
        gone.retain(|result| !now.contains(result));
        self.prompt_log.note(Rewrite {
            cause,
            messages: (before.len(), after.len()),
            digests: (together(&before), together(&after)),
            calls: gone.into_iter().map(|(id, _)| id).collect(),
        });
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

impl ConversationManager {
    /// Record what left the client, never grant read or edit authority from a receipt.
    pub(super) fn record_delivery(
        &mut self,
        stamp: crate::api::client::RequestStamp,
        request: &[ApiMessage],
    ) {
        use crate::runtime::task_state::{
            TaskState,
            evidence::{Delivery, RewriteRecord, ShownResult, digest},
        };
        let Some(doc) = &self.task_doc else { return };
        self.results.current_request = Some(stamp.id.clone());
        let mut results = Vec::new();
        let mut unlinked_results = 0;
        for (local, sent) in self.api_messages.iter().zip(request) {
            let (Content::Blocks(before), Content::Blocks(after)) = (&local.content, &sent.content)
            else {
                if matches!(&sent.content, Content::Text(text) if super::admission::is_result_text(text))
                {
                    unlinked_results += 1;
                }
                continue;
            };
            for (source, shown) in before.iter().zip(after) {
                let (
                    ContentBlock::ToolResult {
                        tool_use_id,
                        content: body,
                        ..
                    },
                    ContentBlock::ToolResult {
                        tool_use_id: provider,
                        content,
                        ..
                    },
                ) = (source, shown)
                else {
                    continue;
                };
                let Some(&number) = self.results.numbers.get(tool_use_id) else {
                    unlinked_results += 1;
                    continue;
                };
                results.push(ShownResult {
                    number,
                    provider_sha256: digest(provider),
                    sha256: digest(content),
                    cleared: body == super::old_reads::CLEARED,
                    feedback_sources: self
                        .prompt_log
                        .result_lists
                        .get(tool_use_id)
                        .map(|list| list.sources.clone())
                        .unwrap_or_default(),
                });
            }
        }
        let question_sources = self
            .prompt_log
            .question_list
            .as_ref()
            .filter(|list| {
                request
                    .iter()
                    .any(|m| matches!(&m.content,Content::Text(text) if text.ends_with(&list.text)))
            })
            .map(|list| list.sources.clone())
            .unwrap_or_default();
        let numbers = &self.results.numbers;
        let rewrites = std::mem::take(&mut self.prompt_log.unreceipted)
            .into_iter()
            .map(|one| {
                let sources: Vec<u64> = one
                    .calls
                    .iter()
                    .filter_map(|id| numbers.get(id).copied())
                    .collect();
                RewriteRecord {
                    cause: one.cause.name().into(),
                    unnumbered_sources: (one.calls.len() - sources.len()) as u64,
                    sources,
                    before: one.digests.0,
                    after: one.digests.1,
                }
            })
            .collect();
        let delivery = Delivery {
            request_id: stamp.id,
            pulse: doc.completed_turns.len() + 1,
            protocol: stamp.protocol.into(),
            context_sha256: stamp.context_sha256,
            results,
            question_sources,
            unlinked_results,
            missed_before: 0,
            rewrites,
            omitted_rewrites: std::mem::take(&mut self.prompt_log.omitted),
        };
        let state = TaskState::state_dir_from(self.tool_operator.working_dir());
        // No request builds on a receipt, so none is held back for one. A receipt that cannot be
        // written waits in memory and is counted in `missed_before` if too many wait. Those that
        // wait when the process ends are lost, and nothing counts them.
        self.results.hold(delivery);
        if self.results.flush(&state, &doc.info.id).is_err() {
            if !self.results.degraded {
                tracing::warn!("Could not save request evidence");
            }
            self.results.degraded = true;
        }
    }
}
