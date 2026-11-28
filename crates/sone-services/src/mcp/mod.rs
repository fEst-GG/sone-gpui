mod call;
mod catalog;
mod dispatcher;
mod guard;
mod listener;
mod protocol;
mod server;
mod service;
#[cfg(test)]
mod tests;

pub use call::{ToolCall, ToolError, ToolReply, ToolResult};
pub use catalog::TOOLS;
pub use server::McpServer;
pub use service::{McpConfig, McpService, McpStatus};

pub fn generate_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
