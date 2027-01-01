//! Only the request history loses the pair. Progress and events use the task document.
use super::*;
use crate::state::conversation::prompt_log::RewriteCause;

impl ConversationManager {
    pub(in crate::state::conversation) fn cut_refused_renames(&mut self, question: usize) -> bool {
        let refused = std::mem::take(&mut self.ledger.refused_renames);
        if refused.is_empty() {
            return false;
        }
        let end = self.api_messages.len();
        let Some(start) = self.api_messages[question + 1..]
            .iter()
            .rposition(|m| m.role == "assistant")
            .map(|i| question + 1 + i)
        else {
            return false;
        };
        let Some(exchange) = self.api_messages.get(start..start + 2) else {
            return false;
        };
        let mut pair = exchange.to_vec();
        let [call, result] = pair.as_mut_slice() else {
            return false;
        };
        let mut lists = Vec::new();
        match (&mut call.content, &mut result.content) {
            (Content::Blocks(calls), Content::Blocks(results)) => {
                results.retain(|block| {
                    if let ContentBlock::ToolResult {
                        tool_use_id,
                        is_error: true,
                        ..
                    } = block
                        && let Some(list) = refused.get(tool_use_id)
                    {
                        lists.push(list.as_str());
                        return false;
                    }
                    true
                });
                if lists.len() != refused.len() {
                    return false;
                }
                calls.retain(|block| {
                    !matches!(block, ContentBlock::ToolUse { id, .. } if refused.contains_key(id))
                });
                if results.is_empty() {
                    pair.clear();
                }
            }
            (Content::Text(_), Content::Text(_)) if self.round.only_refused(&refused) => {
                lists.extend(refused.values().map(String::as_str));
                pair.clear();
            }
            _ => return false,
        }
        let list = format!("\n{}", lists.join("\n"));
        let sources = refused
            .keys()
            .filter_map(|id| self.results.numbers.get(id).copied())
            .collect();
        let feedback = super::super::prompt_log::Feedback {
            text: list,
            sources,
        };
        self.rewrite_history(RewriteCause::RefusedRename, question..end, |this| {
            this.api_messages.splice(start..start + 2, pair);
            // Attach to the request copy, never to evidence used for read authority.
            for message in this.api_messages[question + 1..].iter_mut().rev() {
                if let Content::Blocks(blocks) = &mut message.content
                    && let Some(ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        ..
                    }) = blocks
                        .iter_mut()
                        .rev()
                        .find(|b| matches!(b, ContentBlock::ToolResult { .. }))
                {
                    if let Some((id, receipt)) = &this.ledger.next_file_receipt
                        && id == tool_use_id
                    {
                        content.clone_from(receipt);
                    }
                    if !content.ends_with(&feedback.text) {
                        this.prompt_log
                            .result_lists
                            .insert(tool_use_id.clone(), feedback);
                    }
                    return;
                }
            }
            if let Content::Text(text) = &mut this.api_messages[question].content {
                if let Some(old) = this.prompt_log.question_list.take()
                    && text.ends_with(&old.text)
                {
                    text.truncate(text.len() - old.text.len());
                }
                if !text.ends_with(&feedback.text) {
                    text.push_str(&feedback.text);
                    this.prompt_log.question_list = Some(feedback);
                }
            }
        });
        true
    }
}
