//! A call that the output limit cut never starts, so it has no result. The model is asked for it
//! once more, with more room where the window has it.
use super::ConversationManager;
use super::prompt_log::RewriteCause;
use crate::api::client::canonical_tool_name;
use crate::runtime::RuntimeSignal;
use crate::runtime::UiUpdate;
use crate::runtime::token_count::token_count;
use crate::state::ToolStatus;
use crate::types::{ApiMessage, Content, ContentBlock};
use std::collections::HashMap;
use tokio::sync::mpsc;

pub(super) struct CutCall {
    pub tool: String,
    /// The round and the output limit that cut it.
    pub round: usize,
    pub limit: usize,
    /// The complete call has not come yet.
    pub open: bool,
}

impl CutCall {
    /// The room for an answer. The model may take another step before it sends the complete call.
    pub(super) fn wanted_output(&self) -> usize {
        if self.open { self.limit * 2 } else { 0 }
    }

    /// A call with wrong arguments is not complete: the model has to send all of it again.
    pub(super) fn close_when_complete(
        &mut self,
        calls: &[ContentBlock],
        refused: &HashMap<String, String>,
    ) {
        let cut = canonical_tool_name(&self.tool);
        self.open &= !calls.iter().any(|call| {
            matches!(call, ContentBlock::ToolUse { id, name, .. }
                if canonical_tool_name(name) == cut && !refused.contains_key(id))
        });
    }

    /// Why the pulse ends after the second cut.
    pub(super) fn cut_again(&self, first: &CutCall) -> String {
        let more = match (first.open, self.limit < first.limit * 2) {
            (true, true) => {
                " There was no room for a longer answer. Start the model server with a larger window, or ask for less at once."
            }
            (true, false) => "",
            // The complete call came. This is another one, and a pulse recovers only one.
            (false, _) => " Ask for less at once.",
        };
        format!(
            "incomplete_tool_call: {} was cut at {} tokens and again at {}. It did not run.{more}",
            self.tool, first.limit, self.limit
        )
    }

    fn correction(&self, new_limit: usize) -> String {
        let (tool, limit) = (&self.tool, self.limit);
        let advice = match (new_limit > limit, tool.as_str()) {
            (true, _) => {
                format!("You now have {new_limit} tokens. Send the complete call again.")
            }
            (false, "write_file") => format!(
                "Send a smaller one. Write the first part of the file now, at most {} lines, and add the rest with edit_file.",
                (new_limit / 25).max(10)
            ),
            (false, _) => "Send a smaller one.".to_string(),
        };
        format!(
            "tool_error {tool}:\nYour tool call was cut at {limit} tokens and did not run. {advice}"
        )
    }
}

impl ConversationManager {
    /// Marks the calls of this round as not run.
    pub(super) fn record_cut_calls(
        &mut self,
        calls: &[ContentBlock],
        round: usize,
        limit: usize,
        updates: Option<&mpsc::UnboundedSender<UiUpdate>>,
    ) -> CutCall {
        let mut tool = String::new();
        for call in calls {
            if let ContentBlock::ToolUse { id, name, .. } = call {
                self.set_tool_call_status(id, ToolStatus::Cancelled, updates);
                tool.clone_from(name);
            }
        }
        let line = format!("[cut call] {tool} was cut at {limit} tokens and did not run.");
        let signal = RuntimeSignal::TranscriptLine { line };
        self.publish(signal, updates);
        CutCall {
            tool,
            round,
            limit,
            open: true,
        }
    }

    /// Adds the request for a new call.
    pub(super) fn retry_cut_call(&mut self, cut: &CutCall, assistant_text: &str) {
        let text = format!("{assistant_text}\n[tool call cut at the output limit]");
        for (role, text) in [
            ("assistant", text.trim_start().to_string()),
            ("user", cut.correction(0)),
        ] {
            self.api_messages.push(ApiMessage {
                role: role.to_string(),
                content: Content::Text(text),
                cache_hint: None,
            });
        }
    }

    /// The new limit is known only after the request was admitted, so the longest text that it can
    /// lead to is admitted.
    pub(super) fn make_room_for_correction(&mut self, cut: &CutCall) {
        let texts = [cut.correction(cut.limit * 2), cut.correction(cut.limit)];
        let longest = texts.into_iter().max_by_key(|text| token_count(text));
        self.set_correction(longest.unwrap_or_default());
    }

    pub(super) fn ask_for_cut_call_again(&mut self, cut: &CutCall, new_limit: usize) {
        self.set_correction(cut.correction(new_limit));
    }

    fn set_correction(&mut self, text: String) {
        let last = self.api_messages.len().saturating_sub(1);
        let all = last..self.api_messages.len();
        self.rewrite_history(RewriteCause::BudgetPrune, all, |this| {
            if let Some(message) = this.api_messages.last_mut() {
                message.content = Content::Text(text);
            }
        });
    }
}
