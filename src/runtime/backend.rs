use anyhow::Result;
use futures::Stream;
use serde::{Deserialize, Serialize};
use std::pin::Pin;

use crate::runtime::RuntimeEnvelope;
use crate::types::ApiMessage;

pub type SignalStream = Pin<Box<dyn Stream<Item = Result<RuntimeEnvelope>> + Send>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelBackendKind {
    LocalRuntime,
    ApiServer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelProtocol {
    MessagesV1,
    ChatCompat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolCallMode {
    Structured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ToolPolicy {
    #[default]
    Full,
    Plan,
    Chat,
}

/// Which of the permitted tools a request offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ToolSet {
    /// All but those that a task has to ask for.
    #[default]
    Full,
    /// These too.
    FullWith(Vec<String>),
    /// Search, read and edit, with the named tools beside them.
    Targeted(Vec<String>),
}

pub trait ModelBackend: Send + Sync {
    fn backend_kind(&self) -> ModelBackendKind;
    fn protocol(&self) -> ModelProtocol;
    fn supports_structured_tools(&self) -> bool;
    fn is_local(&self) -> bool;
    fn create_stream(
        &self,
        messages: &[ApiMessage],
    ) -> impl std::future::Future<Output = Result<SignalStream>> + Send;
}
