mod host;
mod metadata;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use gpui_kit::*;
use sone_services::mpris::{MprisCommand, MprisHandle, MprisRequest, TrackMetadata};
use tidal_client::tidal_api::FavoriteKind;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::backend::AppState;
use crate::collection::Library;
use crate::deep_link::DeepLinks;
use crate::main_window::MainWindow;
use crate::maximized_player::MaximizedPlayer;
use crate::playback::{Player, Repeat, Seeked};
use crate::video::VideoPlayer;
use host::ChannelMprisHost;
pub(crate) use metadata::build_metadata;
use metadata::build_video_metadata;

pub trait MprisSink: 'static {
    fn send(&self, command: MprisCommand);
}

impl MprisSink for MprisHandle {
    fn send(&self, command: MprisCommand) {
        MprisHandle::send(self, command);
    }
}

#[derive(Clone, PartialEq)]
struct PublishedState {
    metadata: Option<TrackMetadata>,
    is_playing: bool,
    is_stopped: bool,
    volume: f32,
    is_shuffled: bool,
    repeat: Repeat,
    is_fullscreen: bool,
}

pub struct MediaSession {
    sink: Box<dyn MprisSink>,
    player: Entity<Player>,
    video: Entity<VideoPlayer>,
    published: Option<PublishedState>,
    _request_task: Task<()>,
    _subscriptions: [Subscription; 6],
}

struct ActiveSession(#[allow(dead_code)] Entity<MediaSession>);

impl Global for ActiveSession {}

impl MediaSession {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let (sender, requests) = unbounded_channel();
        let audio_commands = AppState::global(cx).audio_commands.clone();
        let host = Arc::new(ChannelMprisHost::new(sender, audio_commands));
        let sink = Box::new(MprisHandle::new(host));
        let session = Self::with_sink(sink, requests, player, cx);
        cx.set_global(ActiveSession(session));
    }

    pub(crate) fn with_sink(
        sink: Box<dyn MprisSink>,
        requests: UnboundedReceiver<MprisRequest>,
        player: Entity<Player>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let request_task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                let mut requests = requests;
                while let Some(request) = requests.recv().await {
                    let is_alive = this
                        .update(cx, |this, cx| this.handle_request(request, cx))
                        .is_ok();
                    if !is_alive {
                        break;
                    }
                }
            });
            let video = VideoPlayer::global(cx);
            let subscriptions = [
                cx.observe(&player, |this, _, cx| this.publish(cx)),
                cx.observe(&video, |this, _, cx| this.publish(cx)),
                cx.subscribe(&video, |this, _, event: &Seeked, _| {
                    let position_secs = f64::from(event.position_secs);
                    this.sink.send(MprisCommand::Seeked { position_secs });
                }),
                cx.observe(&Library::global(cx), |this, _, cx| this.publish(cx)),
                cx.observe(&MaximizedPlayer::global(cx), |this, _, cx| this.publish(cx)),
                cx.subscribe(&player, |this, _, event: &Seeked, _| {
                    let position_secs = f64::from(event.position_secs);
                    this.sink.send(MprisCommand::Seeked { position_secs });
                }),
            ];
            let mut session = Self {
                sink,
                player,
                video,
                published: None,
                _request_task: request_task,
                _subscriptions: subscriptions,
            };
            session.publish(cx);
            session
        })
    }

    fn snapshot(&self, cx: &App) -> PublishedState {
        let player = self.player.read(cx);
        let video = self.video.read(cx);
        if let Some(session) = video.session() {
            let id = session.video().id.to_string();
            let is_favorite = Library::global(cx)
                .read(cx)
                .is_favorite(FavoriteKind::Video, &id);
            return PublishedState {
                metadata: Some(build_video_metadata(session.video(), is_favorite)),
                is_playing: session.is_playing(),
                is_stopped: false,
                volume: player.volume(),
                is_shuffled: player.is_shuffled(),
                repeat: player.repeat(),
                is_fullscreen: video.is_maximized(),
            };
        }
        PublishedState {
            metadata: player.current_track().map(|track| {
                let id = track.id.to_string();
                let is_favorite = Library::global(cx)
                    .read(cx)
                    .is_favorite(FavoriteKind::Track, &id);
                build_metadata(track, is_favorite)
            }),
            is_playing: player.is_playing(),
            is_stopped: player.is_stopped(),
            volume: player.volume(),
            is_shuffled: player.is_shuffled(),
            repeat: player.repeat(),
            is_fullscreen: MaximizedPlayer::global(cx).read(cx).is_open(),
        }
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let state = self.snapshot(cx);
        let previous = self.published.replace(state.clone());
        if previous.as_ref() == Some(&state) {
            return;
        }
        let has_changed = |is_changed: fn(&PublishedState, &PublishedState) -> bool| {
            previous.as_ref().is_none_or(|old| is_changed(old, &state))
        };
        let is_track_changed = has_changed(|old, new| old.metadata != new.metadata);
        if is_track_changed {
            match state.metadata.clone() {
                Some(metadata) => self
                    .sink
                    .send(MprisCommand::SetMetadata(Box::new(metadata))),
                None => self.sink.send(MprisCommand::Stop),
            }
        }
        let is_status_changed = has_changed(|old, new| {
            old.is_playing != new.is_playing || old.is_stopped != new.is_stopped
        });
        if state.metadata.is_some() && (is_track_changed || is_status_changed) {
            if state.is_stopped {
                self.sink.send(MprisCommand::Stop);
            } else {
                let is_playing = state.is_playing;
                self.sink
                    .send(MprisCommand::SetPlaybackStatus { is_playing });
            }
        }
        if has_changed(|old, new| old.volume != new.volume) {
            let volume = f64::from(state.volume);
            self.sink.send(MprisCommand::SetVolume { volume });
        }
        if has_changed(|old, new| old.is_shuffled != new.is_shuffled) {
            let enabled = state.is_shuffled;
            self.sink.send(MprisCommand::SetShuffle { enabled });
        }
        if has_changed(|old, new| old.repeat != new.repeat) {
            let mode = state.repeat.to_index();
            self.sink.send(MprisCommand::SetLoopStatus { mode });
        }
        if has_changed(|old, new| old.is_fullscreen != new.is_fullscreen) {
            let fullscreen = state.is_fullscreen;
            self.sink.send(MprisCommand::SetFullscreen { fullscreen });
        }
    }

    fn handle_request(&mut self, request: MprisRequest, cx: &mut Context<Self>) {
        let video = self.video.clone();
        if video.read(cx).is_open() && control_video(&request, &video, cx) {
            return;
        }
        let player = self.player.clone();
        match request {
            MprisRequest::TogglePlay => player.update(cx, |player, cx| player.toggle_play(cx)),
            MprisRequest::Play => player.update(cx, |player, cx| player.resume(cx)),
            MprisRequest::Pause => player.update(cx, |player, cx| player.pause(cx)),
            MprisRequest::Stop => player.update(cx, |player, cx| player.stop(cx)),
            MprisRequest::Next => player.update(cx, |player, cx| player.play_next(cx)),
            MprisRequest::Previous => player.update(cx, |player, cx| player.play_previous(cx)),
            MprisRequest::Seek { offset_secs } => player.update(cx, |player, cx| {
                let position_secs = player.position_secs() + offset_secs as f32;
                seek_or_skip(player, position_secs, cx);
            }),
            MprisRequest::SetPosition {
                track_id,
                position_secs,
            } => player.update(cx, |player, cx| {
                let Some(track) = player.current_track().filter(|track| track.id == track_id)
                else {
                    return;
                };
                let length_secs = f64::from(track.duration);
                let is_in_range =
                    position_secs >= 0. && (length_secs == 0. || position_secs <= length_secs);
                if is_in_range {
                    player.seek(position_secs as f32, cx);
                }
            }),
            MprisRequest::SetVolume { volume } => player.update(cx, |player, cx| {
                player.set_volume((volume as f32).clamp(0., 1.), cx)
            }),
            MprisRequest::SetShuffle { enabled } => player.update(cx, |player, cx| {
                if player.is_shuffled() != enabled {
                    player.toggle_shuffle(cx);
                }
            }),
            MprisRequest::SetLoopMode { mode } => player.update(cx, |player, cx| {
                player.set_repeat(Repeat::from_index(u64::from(mode)), cx)
            }),
            MprisRequest::Raise => {
                MainWindow::show(cx);
                cx.activate(true);
            }
            MprisRequest::Quit => cx.quit(),
            MprisRequest::SetFullscreen { fullscreen } => {
                MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(fullscreen, cx));
            }
            MprisRequest::OpenUri { uri } => {
                DeepLinks::global(cx).update(cx, |deep_links, cx| deep_links.receive(uri, cx));
                if cx.has_global::<MainWindow>() {
                    MainWindow::show_main_layout(cx);
                    cx.activate(true);
                }
            }
        }
    }
}

fn control_video(request: &MprisRequest, video: &Entity<VideoPlayer>, cx: &mut App) -> bool {
    video.update(cx, |video, cx| {
        match request {
            MprisRequest::TogglePlay => video.toggle_play(cx),
            MprisRequest::Play if !video.is_playing() => video.toggle_play(cx),
            MprisRequest::Pause if video.is_playing() => video.toggle_play(cx),
            MprisRequest::Play | MprisRequest::Pause => {}
            MprisRequest::Stop => video.close(cx),
            MprisRequest::Seek { offset_secs } => {
                let position_secs = video
                    .session()
                    .map_or(0., |session| session.position_secs());
                video.seek(position_secs + *offset_secs as f32, cx);
            }
            MprisRequest::SetPosition {
                track_id,
                position_secs,
            } => {
                if video
                    .session()
                    .is_some_and(|session| session.video().id == *track_id)
                {
                    video.seek(*position_secs as f32, cx);
                }
            }
            MprisRequest::SetFullscreen { fullscreen } => video.set_maximized(*fullscreen, cx),
            _ => return false,
        }
        true
    })
}

fn seek_or_skip(player: &mut Player, position_secs: f32, cx: &mut Context<Player>) {
    let Some(track) = player.current_track() else {
        return;
    };
    if track.duration > 0 && position_secs > track.duration as f32 {
        player.play_next(cx);
        return;
    }
    player.seek(position_secs.max(0.), cx);
}
