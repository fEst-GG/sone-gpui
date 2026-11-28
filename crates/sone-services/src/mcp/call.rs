use serde_json::Value;
use tokio::sync::oneshot;

#[derive(Debug, Clone, PartialEq)]
pub enum ToolError {
    InvalidArguments(String),
    Failure(String),
}

pub type ToolResult = Result<Value, ToolError>;

pub struct ToolCall {
    pub name: &'static str,
    pub arguments: Value,
    pub reply: oneshot::Sender<ToolResult>,
}
