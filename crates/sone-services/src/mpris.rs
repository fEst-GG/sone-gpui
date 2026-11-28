use mpris_server::{LoopStatus, Metadata, PlaybackStatus, Player, Time, TrackId};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

#[derive(Debug, Clone, PartialEq)]
pub struct TrackMetadata {
    pub track_id: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub duration_secs: f64,
    pub url: Option<String>,
    pub album_artist: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub content_created: Option<String>,
    pub user_rating: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MprisCommand {
    SetMetadata(Box<TrackMetadata>),
    SetPlaybackStatus { is_playing: bool },
    SetVolume { volume: f64 },
    Seeked { position_secs: f64 },
    SetShuffle { enabled: bool },
    SetLoopStatus { mode: u8 },
    SetFullscreen { fullscreen: bool },
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MprisRequest {
    TogglePlay,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    Seek { offset_secs: f64 },
    SetVolume { volume: f64 },
    SetShuffle { enabled: bool },
    SetLoopMode { mode: u8 },
    SetFullscreen { fullscreen: bool },
    SetPosition { track_id: u64, position_secs: f64 },
    OpenUri { uri: String },
    Raise,
    Quit,
}

pub trait MprisHost: Send + Sync {
    fn handle_request(&self, request: MprisRequest);
    fn position_secs(&self) -> Option<f64>;
}

const TRACK_PATH_PREFIX: &str = "/org/mpris/MediaPlayer2/Track/";

fn parse_track_id(path: &str) -> Option<u64> {
    path.strip_prefix(TRACK_PATH_PREFIX)?.parse().ok()
}

// snapd's mpris interface rejects dotted names, and the snap's desktop file is
// exported as <snap>_<app>. Everything else keeps the reverse-DNS app id
// (Flathub requires it).
fn resolve_bus_names() -> (&'static str, &'static str) {
    if std::env::var("SNAP").is_ok() {
        ("sone", "sone_sone")
    } else {
        ("io.github.lullabyX.sone", "io.github.lullabyX.sone")
    }
}

const FORWARD_TIMEOUT: Duration = Duration::from_secs(2);

pub fn forward_open_uri(uri: &str) -> bool {
    call_running_instance("org.mpris.MediaPlayer2.Player", "OpenUri", &(uri,))
}

pub fn forward_raise() -> bool {
    call_running_instance("org.mpris.MediaPlayer2", "Raise", &())
}

fn call_running_instance<B>(interface: &str, method: &str, body: &B) -> bool
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let (bus_name, _) = resolve_bus_names();
    let destination = format!("org.mpris.MediaPlayer2.{bus_name}");
    zbus::block_on(async {
        let builder = zbus::connection::Builder::session().method_timeout(FORWARD_TIMEOUT);
        let Ok(connection) = builder.build().await else {
            return false;
        };
        connection
            .call_method(
                Some(destination.as_str()),
                "/org/mpris/MediaPlayer2",
                Some(interface),
                method,
                body,
            )
            .await
            .is_ok()
    })
}

pub struct MprisHandle {
    tx: mpsc::UnboundedSender<MprisCommand>,
}

impl MprisHandle {
    pub fn new(host: Arc<dyn MprisHost>) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<MprisCommand>();

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("Failed to build MPRIS tokio runtime");

            let local = tokio::task::LocalSet::new();

            local.block_on(&rt, async move {
                let (bus_name, desktop_entry) = resolve_bus_names();
                let player = match Player::builder(bus_name)
                    .can_play(true)
                    .can_pause(true)
                    .can_go_next(true)
                    .can_go_previous(true)
                    .can_seek(true)
                    .can_control(true)
                    .can_quit(true)
                    .can_raise(true)
                    .can_set_fullscreen(true)
                    .fullscreen(false)
                    .has_track_list(false)
                    .supported_uri_schemes(vec!["tidal".to_string()])
                    .supported_mime_types(vec![
                        "audio/flac".to_string(),
                        "audio/mpeg".to_string(),
                        "audio/mp4".to_string(),
                        "audio/x-m4a".to_string(),
                    ])
                    .rate(1.0)
                    .minimum_rate(1.0)
                    .maximum_rate(1.0)
                    .shuffle(false)
                    .loop_status(LoopStatus::None)
                    .build()
                    .await
                {
                    Ok(p) => Rc::new(p),
                    Err(e) => {
                        log::error!("Failed to build MPRIS player: {e}");
                        return;
                    }
                };

                // Identity + desktop entry so KDE/GNOME can associate with the window
                player.set_identity("SONE").await.ok();
                player.set_desktop_entry(desktop_entry).await.ok();

                // Wire control callbacks
                let on_request = {
                    let host = Arc::clone(&host);
                    Arc::new(move |request: MprisRequest| host.handle_request(request))
                };

                let send = Arc::clone(&on_request);
                player.connect_play_pause(move |_| send(MprisRequest::TogglePlay));

                let send = Arc::clone(&on_request);
                player.connect_play(move |_| send(MprisRequest::Play));

                let send = Arc::clone(&on_request);
                player.connect_pause(move |_| send(MprisRequest::Pause));

                let send = Arc::clone(&on_request);
                player.connect_stop(move |_| send(MprisRequest::Stop));

                let send = Arc::clone(&on_request);
                player.connect_next(move |_| send(MprisRequest::Next));

                let send = Arc::clone(&on_request);
                player.connect_previous(move |_| send(MprisRequest::Previous));

                let send = Arc::clone(&on_request);
                player.connect_seek(move |_, offset| {
                    let offset_secs = offset.as_micros() as f64 / 1_000_000.0;
                    send(MprisRequest::Seek { offset_secs });
                });

                let send = Arc::clone(&on_request);
                player.connect_set_volume(move |_, volume| {
                    send(MprisRequest::SetVolume { volume });
                });

                let send = Arc::clone(&on_request);
                player.connect_set_shuffle(move |_, enabled| {
                    send(MprisRequest::SetShuffle { enabled });
                });

                let send = Arc::clone(&on_request);
                player.connect_set_loop_status(move |_, status| {
                    let mode: u8 = match status {
                        LoopStatus::None => 0,
                        LoopStatus::Playlist => 1,
                        LoopStatus::Track => 2,
                    };
                    send(MprisRequest::SetLoopMode { mode });
                });

                let send = Arc::clone(&on_request);
                player.connect_raise(move |_| send(MprisRequest::Raise));

                let send = Arc::clone(&on_request);
                player.connect_quit(move |_| send(MprisRequest::Quit));

                let send = Arc::clone(&on_request);
                player.connect_set_fullscreen(move |_, fullscreen| {
                    send(MprisRequest::SetFullscreen { fullscreen });
                });

                player.connect_set_rate(move |_, _rate| {
                    // SONE plays at fixed 1.0×; MinimumRate=MaximumRate=1.0 advertises this.
                });

                let send = Arc::clone(&on_request);
                player.connect_open_uri(move |_, uri| {
                    send(MprisRequest::OpenUri {
                        uri: uri.to_string(),
                    });
                });

                let send = Arc::clone(&on_request);
                player.connect_set_position(move |_, track_id, position| {
                    let Some(track_id) = parse_track_id(track_id.as_str()) else {
                        return;
                    };
                    let position_secs = position.as_micros() as f64 / 1_000_000.0;
                    send(MprisRequest::SetPosition {
                        track_id,
                        position_secs,
                    });
                });

                // Run the D-Bus server in the background
                tokio::task::spawn_local(player.run());

                // Publish the live playback position to MPRIS so external media
                // widgets (Plasma, gnome-shell, KDE Connect) show an advancing
                // seek bar. The spec-mandated `Position` property is non-signaled,
                // so clients re-poll on UI updates or extrapolate from the last
                // value — either way they need a fresh anchor.
                let player_for_tick = Rc::clone(&player);
                let host_for_tick = Arc::clone(&host);
                tokio::task::spawn_local(async move {
                    let mut interval = tokio::time::interval(Duration::from_secs(1));
                    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
                    interval.tick().await; // skip immediate first tick
                    loop {
                        interval.tick().await;
                        if player_for_tick.playback_status() != PlaybackStatus::Playing {
                            continue;
                        }
                        // Blocking pool: this runtime also serves D-Bus.
                        let host = Arc::clone(&host_for_tick);
                        let pos = tokio::task::spawn_blocking(move || host.position_secs()).await;
                        if let Ok(Some(secs)) = pos {
                            let micros = (secs * 1_000_000.0) as i64;
                            player_for_tick.set_position(Time::from_micros(micros));
                        }
                    }
                });

                log::info!("MPRIS D-Bus server started");

                // Process commands from the main app
                while let Some(cmd) = rx.recv().await {
                    match cmd {
                        MprisCommand::SetMetadata(track_metadata) => {
                            let TrackMetadata {
                                track_id,
                                title,
                                artist,
                                album,
                                art_url,
                                duration_secs,
                                url,
                                album_artist,
                                track_number,
                                disc_number,
                                content_created,
                                user_rating,
                            } = *track_metadata;
                            let mut metadata = Metadata::new();
                            let track_path = format!("{TRACK_PATH_PREFIX}{track_id}");
                            if let Ok(tid) = TrackId::try_from(track_path.as_str()) {
                                metadata.set_trackid(Some(tid));
                            }
                            metadata.set_title(Some(&title));
                            metadata.set_artist(Some([&artist]));
                            metadata.set_album(Some(&album));
                            if !art_url.is_empty() {
                                metadata.set_art_url(Some(art_url));
                            }
                            metadata.set_length(Some(Time::from_micros(
                                (duration_secs * 1_000_000.0) as i64,
                            )));
                            if let Some(u) = url.filter(|s| !s.is_empty()) {
                                metadata.set_url(Some(u));
                            }
                            if let Some(aa) = album_artist.filter(|s| !s.is_empty()) {
                                metadata.set_album_artist(Some([aa]));
                            }
                            if let Some(n) = track_number {
                                metadata.set_track_number(Some(n as i32));
                            }
                            if let Some(n) = disc_number {
                                metadata.set_disc_number(Some(n as i32));
                            }
                            if let Some(d) = content_created.filter(|s| !s.is_empty()) {
                                metadata.set_content_created(Some(d));
                            }
                            if let Some(r) = user_rating {
                                metadata.set_user_rating(Some(r));
                            }
                            player.set_metadata(metadata).await.ok();
                            player.set_position(Time::ZERO);
                        }
                        MprisCommand::SetPlaybackStatus { is_playing } => {
                            let status = if is_playing {
                                PlaybackStatus::Playing
                            } else {
                                PlaybackStatus::Paused
                            };
                            player.set_playback_status(status).await.ok();
                        }
                        MprisCommand::SetVolume { volume } => {
                            player.set_volume(volume).await.ok();
                        }
                        MprisCommand::Seeked { position_secs } => {
                            let time = Time::from_micros((position_secs * 1_000_000.0) as i64);
                            player.set_position(time);
                            player.seeked(time).await.ok();
                        }
                        MprisCommand::SetShuffle { enabled } => {
                            player.set_shuffle(enabled).await.ok();
                        }
                        MprisCommand::SetLoopStatus { mode } => {
                            let status = match mode {
                                1 => LoopStatus::Playlist,
                                2 => LoopStatus::Track,
                                _ => LoopStatus::None,
                            };
                            player.set_loop_status(status).await.ok();
                        }
                        MprisCommand::SetFullscreen { fullscreen } => {
                            player.set_fullscreen(fullscreen).await.ok();
                        }
                        MprisCommand::Stop => {
                            player.set_position(Time::ZERO);
                            player
                                .set_playback_status(PlaybackStatus::Stopped)
                                .await
                                .ok();
                        }
                    }
                }
            });
        });

        Self { tx }
    }

    pub fn send(&self, cmd: MprisCommand) {
        self.tx.send(cmd).ok();
    }
}

#[cfg(test)]
mod tests;
