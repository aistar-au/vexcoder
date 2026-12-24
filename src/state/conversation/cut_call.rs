//! A call that the output limit cut never starts, so it has no result. The model gets one more
//! request for it, with more room where the window has it.
use super::streaming::emit_stream_update;
use super::{ConversationManager, ConversationStreamUpdate};
use crate::runtime::RuntimeSignal;
use crate::state::ToolStatus;
use crate::types::{ApiMessage, Content, ContentBlock};
use tokio::sync::mpsc;

pub(super) struct CutCall {
    pub tool: String,
    /// The round and the output limit that cut it.
    pub round: usize,
    pub limit: usize,
}

impl CutCall {
    /// Why the pulse ends after the second cut.
    pub(super) fn cut_again(&self, first: &CutCall) -> String {
        let more = match self.limit < first.limit * 2 {
            true => {
                " There was no room for a longer answer. Start the model server with a larger window, or ask for less at once."
            }
            false => "",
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
        updates: Option<&mpsc::UnboundedSender<ConversationStreamUpdate>>,
    ) -> CutCall {
        let mut tool = String::new();
        for call in calls {
            if let ContentBlock::ToolUse { id, name, .. } = call {
                self.set_tool_call_status(id, ToolStatus::Cancelled, updates);
                tool.clone_from(name);
            }
        }
        let line = format!("[cut call] {tool} was cut at {limit} tokens and did not run.");
        let signal = RuntimeSignal::TranscriptLine { line: line.clone() };
        self.publish(signal, updates);
        emit_stream_update(updates, ConversationStreamUpdate::TranscriptLine(line));
        CutCall { tool, round, limit }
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

    /// The new limit is known only after the history was cut for it.
    pub(super) fn ask_for_cut_call_again(&mut self, cut: &CutCall, new_limit: usize) {
        if let Some(message) = self.api_messages.last_mut() {
            message.content = Content::Text(cut.correction(new_limit));
        }
    }
}
