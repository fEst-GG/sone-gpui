use tokio::runtime::Handle;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

use super::call::ToolCall;
use super::server::McpServer;

const SUPERSEDED_MESSAGE: &str = "The server was reconfigured before the token changed";

#[derive(Clone, PartialEq)]
pub struct McpConfig {
    pub port: u16,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum McpStatus {
    Stopped,
    Running { url: String },
    Failed { message: String },
}

enum Command {
    Configure(Option<McpConfig>),
    Replace {
        config: McpConfig,
        fallback: McpConfig,
        reply: oneshot::Sender<Result<(), String>>,
    },
    Quit(oneshot::Sender<()>),
}

pub struct McpService {
    commands: UnboundedSender<Command>,
}

impl McpService {
    pub fn spawn(
        runtime: &Handle,
    ) -> (
        Self,
        UnboundedReceiver<McpStatus>,
        UnboundedReceiver<ToolCall>,
    ) {
        let (commands, command_receiver) = unbounded_channel();
        let (statuses, status_receiver) = unbounded_channel();
        let (calls, call_receiver) = unbounded_channel();
        runtime.spawn(run(command_receiver, statuses, calls));
        (Self { commands }, status_receiver, call_receiver)
    }

    pub fn configure(&self, config: Option<McpConfig>) {
        let _ = self.commands.send(Command::Configure(config));
    }

    pub fn replace(
        &self,
        config: McpConfig,
        fallback: McpConfig,
    ) -> oneshot::Receiver<Result<(), String>> {
        let (reply, reply_receiver) = oneshot::channel();
        let _ = self.commands.send(Command::Replace {
            config,
            fallback,
            reply,
        });
        reply_receiver
    }

    pub fn quit(&self) -> oneshot::Receiver<()> {
        let (done_sender, done_receiver) = oneshot::channel();
        let _ = self.commands.send(Command::Quit(done_sender));
        done_receiver
    }
}

async fn start(
    config: &McpConfig,
    calls: &UnboundedSender<ToolCall>,
    server: &mut Option<McpServer>,
) -> Result<McpStatus, String> {
    let new_server = McpServer::start(config, calls.clone()).await?;
    log::info!("[mcp] listening on 127.0.0.1:{}", new_server.port());
    let status = McpStatus::Running {
        url: new_server.url(),
    };
    *server = Some(new_server);
    Ok(status)
}

async fn start_or_fail(
    config: &McpConfig,
    calls: &UnboundedSender<ToolCall>,
    server: &mut Option<McpServer>,
) -> McpStatus {
    start(config, calls, server)
        .await
        .unwrap_or_else(|message| {
            log::error!("[mcp] {message}");
            McpStatus::Failed { message }
        })
}

async fn run(
    mut commands: UnboundedReceiver<Command>,
    statuses: UnboundedSender<McpStatus>,
    calls: UnboundedSender<ToolCall>,
) {
    let mut server: Option<McpServer> = None;
    while let Some(mut command) = commands.recv().await {
        while !matches!(command, Command::Quit(_)) {
            let Ok(next_command) = commands.try_recv() else {
                break;
            };
            if let Command::Replace { reply, .. } = command {
                let _ = reply.send(Err(SUPERSEDED_MESSAGE.into()));
            }
            command = next_command;
        }
        let command = match (command, &server) {
            (Command::Replace { config, reply, .. }, Some(running_server))
                if config.port == 0 || config.port == running_server.port() =>
            {
                running_server.set_token(&config.token);
                log::info!(
                    "[mcp] token replaced on 127.0.0.1:{}",
                    running_server.port()
                );
                let _ = reply.send(Ok(()));
                let status = McpStatus::Running {
                    url: running_server.url(),
                };
                if statuses.send(status).is_err() {
                    break;
                }
                continue;
            }
            (command, _) => command,
        };
        if let Some(running_server) = server.take() {
            running_server.shutdown().await;
        }
        let status = match command {
            Command::Quit(done_sender) => {
                let _ = done_sender.send(());
                return;
            }
            Command::Configure(None) => McpStatus::Stopped,
            Command::Configure(Some(config)) => start_or_fail(&config, &calls, &mut server).await,
            Command::Replace {
                config,
                fallback,
                reply,
            } => match start(&config, &calls, &mut server).await {
                Ok(status) => {
                    let _ = reply.send(Ok(()));
                    status
                }
                Err(message) => {
                    log::error!("[mcp] {message}");
                    let _ = reply.send(Err(message));
                    start_or_fail(&fallback, &calls, &mut server).await
                }
            },
        };
        if statuses.send(status).is_err() {
            break;
        }
    }
    if let Some(running_server) = server {
        running_server.shutdown().await;
    }
}
