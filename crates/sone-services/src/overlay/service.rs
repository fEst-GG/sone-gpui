use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

use super::hub::OverlayHub;
use super::server::OverlayServer;

#[derive(Debug, Clone, PartialEq)]
pub struct OverlayConfig {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverlayStatus {
    Stopped,
    Running { url: String },
    Failed { message: String },
}

enum Command {
    Configure(Option<OverlayConfig>),
    Quit(oneshot::Sender<()>),
}

pub struct OverlayService {
    hub: Arc<OverlayHub>,
    commands: UnboundedSender<Command>,
}

impl OverlayService {
    pub fn spawn(runtime: &Handle) -> (Self, UnboundedReceiver<OverlayStatus>) {
        let hub = Arc::new(OverlayHub::new());
        let (commands, received) = unbounded_channel();
        let (statuses, status_receiver) = unbounded_channel();
        runtime.spawn(run(hub.clone(), received, statuses));
        (Self { hub, commands }, status_receiver)
    }

    pub fn hub(&self) -> &OverlayHub {
        &self.hub
    }

    pub fn configure(&self, config: Option<OverlayConfig>) {
        let _ = self.commands.send(Command::Configure(config));
    }

    pub fn quit(&self) -> oneshot::Receiver<()> {
        let (done, finished) = oneshot::channel();
        let _ = self.commands.send(Command::Quit(done));
        finished
    }
}

async fn run(
    hub: Arc<OverlayHub>,
    mut commands: UnboundedReceiver<Command>,
    statuses: UnboundedSender<OverlayStatus>,
) {
    let mut server: Option<OverlayServer> = None;
    while let Some(mut command) = commands.recv().await {
        while let Ok(next) = commands.try_recv() {
            if matches!(command, Command::Quit(_)) {
                break;
            }
            command = next;
        }
        if let Some(running) = server.take() {
            running.shutdown().await;
        }
        let config = match command {
            Command::Configure(config) => config,
            Command::Quit(done) => {
                let _ = done.send(());
                return;
            }
        };
        let status = match config {
            None => OverlayStatus::Stopped,
            Some(config) => {
                match OverlayServer::start(hub.clone(), &config.host, config.port).await {
                    Ok(started) => {
                        let url = started.url();
                        log::info!("[overlay] listening on {url}");
                        server = Some(started);
                        OverlayStatus::Running { url }
                    }
                    Err(message) => {
                        log::error!("[overlay] {message}");
                        OverlayStatus::Failed { message }
                    }
                }
            }
        };
        if statuses.send(status).is_err() {
            break;
        }
    }
    if let Some(running) = server {
        running.shutdown().await;
    }
}
