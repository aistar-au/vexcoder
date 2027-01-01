//! One set of bindings per model round. The worker and UI use runtime IDs.
//! Only the copy destined for the next model request receives provider IDs.
use super::ConversationManager;
use super::tools::{
    CheckedCall, missing_mutating_location_prompt, missing_read_only_location_prompt,
};
use crate::api::stream::text_normaliser::ArgumentSource;
use crate::runtime::json_handoff::{CallOrigin, RuntimeSignal};
use crate::types::ContentBlock;
use anyhow::{Result, anyhow, ensure};
use std::collections::{HashMap, HashSet};

/// Retain only siblings of a refused call while the correction is outstanding.
#[derive(Default)]
pub(super) struct CorrectionBudget {
    refused: HashSet<String>,
    hunk_sent: bool,
    insertion: Option<serde_json::Value>,
    admitted: Vec<(String, serde_json::Value)>,
}

#[derive(Default)]
pub(super) struct RoundCalls {
    edit: bool,
    suggests_hunk: bool,
    retry: Option<serde_json::Value>,
    offered: Option<serde_json::Value>,
    native_ids: HashMap<String, String>,
    ingress_ids: HashMap<String, String>,
    provider_ids: HashSet<String>,
    written: String,
    checked: HashMap<String, CheckedCall>,
    refused: HashMap<String, String>,
}

impl RoundCalls {
    pub(super) fn begin(previous: &mut CorrectionBudget, edit: bool) -> Self {
        let retry = previous.insertion.take().filter(|_| edit);
        Self {
            edit,
            retry,
            ..Self::default()
        }
    }

    pub(super) fn bind(
        &mut self,
        signal: &mut RuntimeSignal,
        origin: Option<CallOrigin>,
        manager: &ConversationManager,
    ) -> Result<()> {
        let RuntimeSignal::ToolCallStarted {
            tool_call_id: id,
            tool_name: name,
            arguments: input,
            ..
        } = signal
        else {
            ensure!(origin.is_none(), "misplaced call identity");
            match signal {
                RuntimeSignal::ToolCallCompleted { tool_call_id, .. }
                | RuntimeSignal::ToolCallFailed { tool_call_id, .. }
                | RuntimeSignal::ToolCallStatusUpdated { tool_call_id, .. }
                | RuntimeSignal::ToolCallArgumentsDelta { tool_call_id, .. } => {
                    if let Some(id) = self.ingress_ids.get(tool_call_id) {
                        tool_call_id.clone_from(id);
                    }
                }
                _ => {}
            }
            return Ok(());
        };
        ensure!(
            !id.trim().is_empty() && !self.ingress_ids.contains_key(id),
            "ambiguous runtime call identity"
        );
        let origin = origin.ok_or_else(|| anyhow!("missing provider call binding"))?;
        let client = &manager.client;
        let pulse = manager
            .task_doc
            .as_ref()
            .map_or(1, |doc| (doc.completed_turns.len() as u16).wrapping_add(1));
        let dispatch_id =
            crate::runtime::json_handoff::generate_tool_call_id(&manager.dispatch_counter, pulse)?;
        self.ingress_ids
            .insert(std::mem::replace(id, dispatch_id.clone()), dispatch_id);
        let malformed = matches!(origin, CallOrigin::RejectedNative { .. });
        let source = match origin {
            CallOrigin::Native { id: provider } | CallOrigin::RejectedNative { id: provider } => {
                ensure!(
                    self.written.is_empty()
                        && !provider.trim().is_empty()
                        && self.provider_ids.insert(provider.clone()),
                    "ambiguous provider call identity"
                );
                self.native_ids.insert(id.clone(), provider);
                ArgumentSource::Json
            }
            CallOrigin::Written { text, source } => {
                ensure!(
                    self.native_ids.is_empty() && !text.is_empty(),
                    "ambiguous written call identity"
                );
                self.written.push_str(&text);
                source
            }
        };
        if malformed {
            self.refused.insert(
                id.clone(),
                format!("{name} did not run: incomplete_tool_arguments: expected one JSON object"),
            );
            return Ok(());
        }
        if !client.allows_tool(name) {
            self.refused
                .insert(id.clone(), format!("{name} is not in the selected tools"));
            return Ok(());
        }
        // Only a native resubmission immediately after the refused proposal.
        // Bind the marked hunk before schema, policy, approval and dispatch.
        if name == "apply_patch"
            && self.native_ids.contains_key(id)
            && self.retry.take().as_ref() == Some(input)
            && let Some(marked) = manager.read_pages.compare_patch(
                input,
                manager.task_id(),
                crate::tools::operator::marked_insertion,
            )
        {
            input["patch"] = marked.into();
        }
        match CheckedCall::new(
            id,
            name,
            input.clone(),
            source,
            client.tool_policy(),
            client.extra_tool_definitions(),
        ) {
            Ok(call) => {
                *name = call.name().to_owned();
                *input = call.input().clone();
                self.checked.insert(id.clone(), call);
            }
            Err(reason) => {
                let prompt = missing_read_only_location_prompt(name, input)
                    .or_else(|| missing_mutating_location_prompt(name, input));
                let mut reason = match prompt {
                    Some(prompt) => format!("{prompt} {reason}"),
                    None => reason,
                };
                if name == "apply_patch"
                    && input.get("content").is_none()
                    && let Some(hint) = manager.read_pages.compare_patch(
                        input,
                        manager.task_id(),
                        crate::tools::operator::patch_feedback,
                    )
                {
                    if self.native_ids.contains_key(id)
                        && input.as_object().is_some_and(|o| o.len() == 2)
                    {
                        self.suggests_hunk = self.edit
                            && matches!(hint, crate::tools::operator::PatchFeedback::Hunk(_));
                        self.offered = Some(input.clone());
                    }
                    reason.push('\n');
                    reason.push_str(hint.message());
                }
                self.refused.insert(id.clone(), reason);
            }
        }
        Ok(())
    }

    pub(super) fn written(&self) -> &str {
        &self.written
    }

    pub(super) fn checked(&self, id: &str) -> Result<&CheckedCall, &str> {
        self.checked.get(id).ok_or_else(|| {
            self.refused
                .get(id)
                .map_or("missing checked call", String::as_str)
        })
    }

    pub(super) fn parallel<'a>(&'a self, calls: &[ContentBlock]) -> Option<Vec<&'a CheckedCall>> {
        calls
            .iter()
            .map(|block| {
                let ContentBlock::ToolUse { id, .. } = block else {
                    return None;
                };
                self.checked.get(id)
            })
            .collect()
    }

    /// Give a single native edit one chance to use its first concrete hunk.
    /// Otherwise a second refusal of the same tool ends the round before any effect.
    /// Only a complete accepted round restores that opportunity.
    pub(super) fn correction_failed(
        &mut self,
        calls: &[ContentBlock],
        previous: &mut CorrectionBudget,
    ) -> Option<String> {
        let mut refused = HashSet::new();
        for block in calls {
            if let ContentBlock::ToolUse { id, name, .. } = block
                && let Some(reason) = self.refused.get(id)
            {
                let deliver = calls.len() == 1 && self.suggests_hunk && !previous.hunk_sent;
                if previous.refused.contains(name) && !deliver {
                    return Some(format!("Wrong tool arguments twice. {reason}"));
                }
                previous.hunk_sent |= self.suggests_hunk;
                refused.insert(name.clone());
            }
        }
        if calls.is_empty() {
            return None;
        }
        // A corrected response can repeat the entire batch. Match each
        // previously admitted sibling at most once. Equal calls within
        // a new batch still have independent identities and outcomes.
        let mut matched = HashSet::new();
        for block in calls {
            let ContentBlock::ToolUse {
                id, name, input, ..
            } = block
            else {
                continue;
            };
            if self.checked.contains_key(id)
                && let Some((ordinal, _)) = previous
                    .admitted
                    .iter()
                    .enumerate()
                    .find(|(n, (tool, args))| !matched.contains(n) && tool == name && args == input)
            {
                matched.insert(ordinal);
                self.checked.remove(id);
                self.refused.insert(
                    id.clone(),
                    "Not run. The same call was already answered.".into(),
                );
            }
        }
        if calls.len() == 1 {
            previous.insertion = self.offered.take();
        }
        if refused.is_empty() {
            previous.hunk_sent = false;
            previous.refused.clear();
            previous.admitted.clear();
        } else {
            previous.refused.extend(refused);
            previous.admitted.extend(
                self.checked
                    .values()
                    .map(|call| (call.name().to_owned(), call.input().clone())),
            );
        }
        None
    }

    pub(super) fn remember_ids(&self, manager: &mut ConversationManager) {
        // Forget bindings as their calls leave history. Identical provider
        // IDs in different rounds still map to distinct dispatch IDs.
        let live: HashSet<_> = manager
            .api_messages
            .iter()
            .filter_map(|message| match &message.content {
                crate::types::Content::Blocks(blocks) => Some(blocks),
                _ => None,
            })
            .flatten()
            .filter_map(|block| match block {
                ContentBlock::ToolUse { id, .. } => Some(id),
                _ => None,
            })
            .collect();
        manager.provider_ids.retain(|id, _| live.contains(id));
        manager.provider_ids.extend(self.native_ids.clone());
    }
}

impl ConversationManager {
    /// Keep dispatch identities stable for cursors, revocation and cancellation.
    /// Only the request copy carries the provider's names for these calls.
    pub(super) fn request_messages(&self) -> Vec<crate::types::ApiMessage> {
        let mut messages = self.api_messages.clone();
        for message in &mut messages {
            if message.role == Self::FEEDBACK_ROLE {
                message.role = "user".into();
            }
            message.cache_hint = None;
            let crate::types::Content::Blocks(blocks) = &mut message.content else {
                continue;
            };
            for block in blocks {
                if let ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } = block
                    && let Some(list) = self.prompt_log.result_lists.get(tool_use_id)
                {
                    content.push_str(&list.text);
                }
                let id = match block {
                    ContentBlock::ToolUse { id, .. }
                    | ContentBlock::ToolResult {
                        tool_use_id: id, ..
                    } => id,
                    _ => continue,
                };
                if let Some(provider) = self.provider_ids.get(id) {
                    id.clone_from(provider);
                }
            }
        }
        messages
    }
}
