use serde_json::Value;
use tokio::sync::{oneshot, OwnedSemaphorePermit};

#[derive(Debug, Clone, PartialEq)]
pub enum ToolError {
    InvalidArguments(String),
    Failure(String),
}

pub type ToolResult = Result<Value, ToolError>;

pub struct ToolReply {
    sender: oneshot::Sender<ToolResult>,
    _permit: OwnedSemaphorePermit,
}

impl ToolReply {
    pub(super) fn new(sender: oneshot::Sender<ToolResult>, permit: OwnedSemaphorePermit) -> Self {
        Self {
            sender,
            _permit: permit,
        }
    }

    pub fn send(self, result: ToolResult) {
        let _ = self.sender.send(result);
    }
}

pub struct ToolCall {
    pub name: &'static str,
    pub arguments: Value,
    pub reply: ToolReply,
}
