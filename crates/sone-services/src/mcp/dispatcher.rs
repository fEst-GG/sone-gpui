use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{oneshot, Semaphore};

use super::call::{ToolCall, ToolReply, ToolResult};

const MAX_CALLS_IN_FLIGHT: usize = 4;
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const STOPPING_MESSAGE: &str = "The SONE MCP server is stopping";
const BUSY_MESSAGE: &str = "SONE is busy with other tool calls; retry in a moment";
const TIMEOUT_MESSAGE: &str =
    "SONE is still working on the tool call and may complete it; check the result before retrying";

pub(super) enum Dispatch {
    Reply(ToolResult),
    Refusal(&'static str),
    Outage,
}

pub(super) struct Dispatcher {
    calls: UnboundedSender<ToolCall>,
    permits: Arc<Semaphore>,
    is_closing: AtomicBool,
}

impl Dispatcher {
    pub(super) fn new(calls: UnboundedSender<ToolCall>) -> Self {
        Self {
            calls,
            permits: Arc::new(Semaphore::new(MAX_CALLS_IN_FLIGHT)),
            is_closing: AtomicBool::new(false),
        }
    }

    pub(super) fn refuse_calls(&self) {
        self.is_closing.store(true, Ordering::SeqCst);
    }

    fn is_closing(&self) -> bool {
        self.is_closing.load(Ordering::SeqCst)
    }

    pub(super) async fn dispatch(&self, name: &'static str, arguments: Value) -> Dispatch {
        let Ok(permit) = self.permits.clone().try_acquire_owned() else {
            return Dispatch::Refusal(BUSY_MESSAGE);
        };
        if self.is_closing() {
            return Dispatch::Refusal(STOPPING_MESSAGE);
        }
        let (sender, reply_receiver) = oneshot::channel();
        let call = ToolCall {
            name,
            arguments,
            reply: ToolReply::new(sender, permit),
        };
        if self.calls.send(call).is_err() {
            return Dispatch::Outage;
        }
        match tokio::time::timeout(CALL_TIMEOUT, reply_receiver).await {
            Ok(Ok(result)) => Dispatch::Reply(result),
            Ok(Err(_)) => Dispatch::Outage,
            Err(_) => Dispatch::Refusal(TIMEOUT_MESSAGE),
        }
    }
}
