use super::edit_loop::EditLoopOutcome;
use super::json_handoff::RuntimeSignal;
use super::task_document::PulseOutcome;
use super::validation::ValidationResult;
use crate::state::{StreamBlock, ToolApprovalRequest};
use crate::types::StreamChunkMetadata;
use crate::usage::PulseTokens;

/// The end of a pulse that failed: the code and the text of `RuntimeSignal::Error`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct PulseError {
    pub code: String,
    pub message: String,
    /// What the pulse had changed before it failed.
    pub changed_files: Vec<String>,
}

impl PulseError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            changed_files: Vec::new(),
        }
    }
}

impl From<String> for PulseError {
    fn from(message: String) -> Self {
        Self::new("runtime_error", message)
    }
}

impl From<anyhow::Error> for PulseError {
    fn from(error: anyhow::Error) -> Self {
        let own: Option<&Self> = error.downcast_ref();
        let code = own.map_or("runtime_error", |own| &own.code);
        Self::new(code, error.to_string())
    }
}

pub enum UiUpdate {
    TranscriptLine(String),
    StreamDelta(String),
    StreamBlockStart {
        index: usize,
        block: StreamBlock,
    },
    StreamBlockDelta {
        index: usize,
        delta: String,
    },
    ToolCallArgumentsUpdated {
        tool_call_id: String,
        tool_name: Option<String>,
        arguments: serde_json::Value,
    },
    StreamBlockComplete {
        index: usize,
    },
    /// What the conversation applied to its own task document, or a line of a running command.
    Signal(Box<RuntimeSignal>),
    ToolApprovalRequest(ToolApprovalRequest),
    ServerMetadata(Box<StreamChunkMetadata>),
    CommandSessionStarted {
        session_id: u64,
        command: String,
    },
    CommandSessionAttached {
        session_id: u64,
        pid: Option<u32>,
    },
    EditLoopComplete {
        outcome: EditLoopOutcome,
        last_validation_result: Option<ValidationResult>,
    },
    CommandSessionFinished {
        session_id: u64,
    },
    /// The one end of a pulse, as the conversation recorded it. A pulse that failed ends with
    /// `Error`, which has the code.
    PulseComplete {
        outcome: PulseOutcome,
        tokens: PulseTokens,
        changed_files: Vec<String>,
    },
    Error(PulseError),

    ContextCompacted {
        messages_before: usize,
        messages_after: usize,
        summary: String,
    },
}
