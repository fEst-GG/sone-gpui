use std::path::PathBuf;
use std::sync::Arc;

use sone_core::crypto::Crypto;
use sone_services::discord::DiscordCommand;
use sone_services::scrobble::ScrobbleManager;
use tidal_client::settings::{self, ScrobbleSettings, Settings};
use tokio::sync::mpsc::UnboundedReceiver;

use super::command::{DiscordTrack, ReportCommand, StartReport};
use super::services::{configure_discord, register_providers, ReportServices};
use super::ReportSink;
use sone_net::proxy_http::ProxiedHttp;
use tokio::sync::mpsc::UnboundedSender;

pub struct ServiceReports {
    commands: UnboundedSender<ReportCommand>,
}

impl ReportSink for ServiceReports {
    fn send(&self, command: ReportCommand) {
        let _ = self.commands.send(command);
    }
}

pub struct WorkerContext {
    pub services: ReportServices,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub crypto: Arc<Crypto>,
    pub http: ProxiedHttp,
}

impl ServiceReports {
    pub fn channel() -> (Self, UnboundedReceiver<ReportCommand>) {
        let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
        (Self { commands }, receiver)
    }
}

pub async fn run(context: WorkerContext, mut commands: UnboundedReceiver<ReportCommand>) {
    register_providers(&context.services.scrobble, &context.settings, &context.http).await;
    let manager = context.services.scrobble.clone();
    tokio::spawn(async move { manager.drain_queue().await });
    while let Some(command) = commands.recv().await {
        apply(&context, command).await;
    }
}

fn send_discord(context: &WorkerContext, track: DiscordTrack) {
    context.services.discord.send(DiscordCommand::SetMetadata {
        title: track.title,
        artist: track.artist,
        album: track.album,
        art_url: track.art_url,
        duration_secs: track.duration_secs,
        url: track.url,
        quality_text: track.quality_text,
    });
}

async fn apply(context: &WorkerContext, command: ReportCommand) {
    let discord = &context.services.discord;
    let manager = &context.services.scrobble;
    match command {
        ReportCommand::Started(play) => {
            let StartReport {
                scrobble,
                discord: track,
            } = *play;
            let start = manager.begin_track(scrobble).await;
            send_discord(context, track);
            discord.send(DiscordCommand::SetPlaying {
                is_playing: true,
                position_secs: 0.,
            });
            let manager = manager.clone();
            tokio::spawn(async move { manager.announce_track(start).await });
        }
        ReportCommand::Paused { position_secs } => {
            manager.on_pause().await;
            discord.send(DiscordCommand::SetPlaying {
                is_playing: false,
                position_secs,
            });
        }
        ReportCommand::Resumed { position_secs } => {
            manager.on_resume().await;
            discord.send(DiscordCommand::SetPlaying {
                is_playing: true,
                position_secs,
            });
        }
        ReportCommand::Seeked { position_secs } => {
            manager.on_seek().await;
            discord.send(DiscordCommand::Seeked { position_secs });
        }
        ReportCommand::Finished => {
            if let Some(track) = manager.take_finished().await {
                spawn_scrobble(manager, track);
            }
        }
        ReportCommand::Stopped => {
            discord.send(DiscordCommand::Stop);
            if let Some(track) = manager.take_stopped().await {
                spawn_scrobble(manager, track);
            }
        }
        ReportCommand::SignedIn => {
            if let Some(stored) = settings::load(&context.settings_path, &context.crypto) {
                configure_discord(discord.as_ref(), &stored);
            }
        }
        ReportCommand::SignedOut => {
            manager.disconnect_all().await;
            discord.send(DiscordCommand::Stop);
            discord.send(DiscordCommand::Disconnect);
            forget_credentials(context);
        }
        ReportCommand::Quit(done) => {
            discord.send(DiscordCommand::Disconnect);
            manager.flush().await;
            let _ = done.send(());
        }
    }
}

fn spawn_scrobble(manager: &Arc<ScrobbleManager>, track: sone_services::scrobble::ScrobbleTrack) {
    let manager = manager.clone();
    tokio::spawn(async move { manager.dispatch_scrobble(track).await });
}

fn forget_credentials(context: &WorkerContext) {
    let path = &context.settings_path;
    let Some(mut stored) = settings::load(path, &context.crypto) else {
        return;
    };
    stored.scrobble = ScrobbleSettings::default();
    if let Err(e) = settings::save(path, &context.crypto, &stored) {
        log::warn!("[reports] the scrobbling accounts were not removed: {e}");
    }
}
