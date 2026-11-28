use std::sync::Arc;

use sone_services::discord::DiscordCommand;
use sone_services::scrobble::ScrobbleManager;
use sone_services::tidal_report::TidalReporter;
use tidal_client::settings::{ScrobbleSettings, Settings};
use tokio::sync::mpsc::UnboundedReceiver;

use super::command::{
    DiscordTrack, ReportCommand, ScrobblerOverview, ScrobblerStatus, StartReport, TidalPlay,
};
use super::services::{configure_discord, register_providers, ReportServices};
use super::ReportSink;
use crate::settings::SettingsFile;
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
    pub settings_file: SettingsFile,
    pub http: ProxiedHttp,
}

impl ServiceReports {
    #[cfg(test)]
    pub fn commands(&self) -> UnboundedSender<ReportCommand> {
        self.commands.clone()
    }

    pub fn channel() -> (Self, UnboundedReceiver<ReportCommand>) {
        let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
        (Self { commands }, receiver)
    }
}

pub async fn run(context: WorkerContext, mut commands: UnboundedReceiver<ReportCommand>) {
    register_providers(&context.services.scrobble, &context.settings, &context.http).await;
    drain(&context.services);
    while let Some(command) = commands.recv().await {
        apply(&context, command).await;
    }
}

fn drain(services: &ReportServices) {
    let manager = services.scrobble.clone();
    let tidal = services.tidal.clone();
    tokio::spawn(async move {
        manager.drain_queue().await;
        tidal.drain_queue().await;
        tidal.drain_outbox().await;
    });
}

async fn start_tidal_play(tidal: &TidalReporter, play: TidalPlay) {
    let TidalPlay {
        track_id,
        duration_secs,
        source,
        meta,
        is_offline,
    } = play;
    tidal.note_stream_resolved(track_id, meta).await;
    match is_offline {
        true => {
            tidal
                .on_offline_track_started(Some(track_id), duration_secs, source)
                .await
        }
        false => {
            tidal
                .on_track_started(Some(track_id), duration_secs, source)
                .await
        }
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
    let tidal = &context.services.tidal;
    match command {
        ReportCommand::Started(play) => {
            let StartReport {
                scrobble,
                discord: track,
                tidal: tidal_play,
            } = *play;
            start_tidal_play(tidal, tidal_play).await;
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
            tidal.on_pause().await;
            manager.on_pause().await;
            discord.send(DiscordCommand::SetPlaying {
                is_playing: false,
                position_secs,
            });
        }
        ReportCommand::Resumed { position_secs } => {
            tidal.on_resume().await;
            manager.on_resume().await;
            discord.send(DiscordCommand::SetPlaying {
                is_playing: true,
                position_secs,
            });
        }
        ReportCommand::Seeked { position_secs } => {
            tidal.on_seek().await;
            manager.on_seek().await;
            discord.send(DiscordCommand::Seeked { position_secs });
        }
        ReportCommand::Finished => {
            tidal.try_finish().await;
            if let Some(track) = manager.take_finished().await {
                spawn_scrobble(manager, track);
            }
        }
        ReportCommand::Stopped => {
            discord.send(DiscordCommand::Stop);
            tidal.on_track_stopped().await;
            if let Some(track) = manager.take_stopped().await {
                spawn_scrobble(manager, track);
            }
        }
        ReportCommand::SignedIn => {
            let file = &context.settings_file;
            if let Some(stored) = file.path().exists().then(|| file.load().ok()).flatten() {
                configure_discord(discord.as_ref(), &stored);
            }
        }
        #[cfg(test)]
        ReportCommand::Barrier(done) => {
            let _ = done.send(());
        }
        ReportCommand::Checkpoint => tidal.checkpoint().await,
        ReportCommand::Drain => drain(&context.services),
        ReportCommand::SetDiscordEnabled(is_enabled) => discord.send(match is_enabled {
            true => DiscordCommand::Connect,
            false => DiscordCommand::Disconnect,
        }),
        ReportCommand::SetDiscordStatusText(text) => {
            discord.send(DiscordCommand::SetStatusText { text })
        }
        ReportCommand::AddScrobbler(provider) => {
            manager.add_provider(provider.0).await;
            drain(&context.services);
        }
        ReportCommand::RemoveScrobbler(name) => manager.remove_provider(&name).await,
        ReportCommand::ListScrobblers(reply) => {
            let statuses = manager.provider_statuses().await.into_iter();
            let overview = ScrobblerOverview {
                statuses: statuses
                    .map(|status| ScrobblerStatus {
                        name: status.name,
                        is_connected: status.connected,
                        username: status.username,
                    })
                    .collect(),
                queue_size: manager.queue_size().await,
            };
            let _ = reply.send(overview);
        }
        ReportCommand::SetPlayReporting(is_enabled) => {
            tidal.set_enabled(is_enabled);
            if is_enabled {
                tidal.drain_queue().await;
            } else {
                tidal.clear_session().await;
            }
        }
        ReportCommand::SignedOut => {
            manager.disconnect_all().await;
            tidal.clear().await;
            discord.send(DiscordCommand::Stop);
            discord.send(DiscordCommand::Disconnect);
            forget_credentials(context);
        }
        ReportCommand::SessionEnded => {
            discord.send(DiscordCommand::Stop);
            discord.send(DiscordCommand::Disconnect);
        }
        ReportCommand::Quit(done) => {
            discord.send(DiscordCommand::Disconnect);
            manager.flush().await;
            tidal.flush().await;
            let _ = done.send(());
        }
    }
}

fn spawn_scrobble(manager: &Arc<ScrobbleManager>, track: sone_services::scrobble::ScrobbleTrack) {
    let manager = manager.clone();
    tokio::spawn(async move { manager.dispatch_scrobble(track).await });
}

fn forget_credentials(context: &WorkerContext) {
    let result = context
        .settings_file
        .update(|stored| stored.scrobble = ScrobbleSettings::default());
    if let Err(e) = result {
        log::warn!("[reports] the scrobbling accounts were not removed: {e}");
    }
}
