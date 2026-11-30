mod controls;
mod frames;
mod idle;
mod session;
mod stream;
mod surface;
mod tasks;
#[cfg(test)]
pub(crate) mod tests;
mod view;

use std::sync::Arc;

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::mpsc::unbounded_channel;

use crate::backend::AppState;
use crate::maximized_player::MaximizedPlayer;
use crate::playback::{PipelineFailed, PipelineFinished, PlaybackRequested, Player, Seeked};
use frames::{FrameSignal, FrameSlot};
use session::TransportCommand;
pub use session::{VideoSession, VideoStatus};
use stream::{describe_failure, resolve_video_uri, UNAVAILABLE_MESSAGE};
use surface::VideoSurface;
use tasks::start_playback;
pub use view::VideoView;

pub struct VideoPlayer {
    player: Entity<Player>,
    session: Option<VideoSession>,
    surface: Entity<VideoSurface>,
    frame_slot: Option<Arc<FrameSlot>>,
    is_maximized: bool,
    position_generation: u64,
    session_tasks: Vec<Task<()>>,
    lookup_task: Option<Task<()>>,
    _subscriptions: [Subscription; 4],
}

struct GlobalVideoPlayer(Entity<VideoPlayer>);

impl Global for GlobalVideoPlayer {}

impl EventEmitter<Seeked> for VideoPlayer {}

impl VideoPlayer {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let video_player = cx.new(|cx| Self::new(player, cx));
        cx.set_global(GlobalVideoPlayer(video_player));
    }

    fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&player, |this, player, cx| {
                if this.session.is_some() && !player.read(cx).is_stopped() {
                    this.close(cx);
                }
            }),
            cx.subscribe(&player, |this, _, _: &PlaybackRequested, _| {
                this.lookup_task = None;
            }),
            cx.subscribe(&player, |this, _, event: &PipelineFailed, cx| {
                this.fail(describe_failure(&event.payload), cx);
            }),
            cx.subscribe(&player, |this, _, _: &PipelineFinished, cx| {
                this.end(cx);
            }),
        ];
        Self {
            player,
            session: None,
            surface: cx.new(|_| VideoSurface::default()),
            frame_slot: None,
            is_maximized: false,
            position_generation: 0,
            session_tasks: Vec::new(),
            lookup_task: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalVideoPlayer>().0.clone()
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalVideoPlayer>()
            .map(|global| global.0.clone())
    }

    pub fn open_global(video: TidalTrack, cx: &mut App) {
        Self::global(cx).update(cx, |this, cx| this.open(video, cx));
    }

    pub fn session(&self) -> Option<&VideoSession> {
        self.session.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.session.as_ref().is_some_and(VideoSession::is_playing)
    }

    pub fn is_maximized(&self) -> bool {
        self.is_maximized
    }

    fn surface(&self) -> &Entity<VideoSurface> {
        &self.surface
    }

    pub fn open(&mut self, video: TidalTrack, cx: &mut Context<Self>) {
        self.lookup_task = None;
        self.close(cx);
        self.player.update(cx, |player, cx| player.suspend(cx));
        let video_id = video.id;
        self.session = Some(VideoSession::new(video));
        let (signals, mut receiver) = unbounded_channel();
        let slot = Arc::new(FrameSlot::new(signals));
        self.frame_slot = Some(Arc::clone(&slot));
        let state = AppState::global(cx);
        let request = state.spawn(resolve_video_uri(state.tidal_client.clone(), video_id));
        let start_task = cx.spawn(async move |this, cx| {
            let result = match request.await {
                Ok(Ok(uri)) => start_playback(&this, uri, slot, cx).await,
                Ok(Err(message)) => Err(message),
                Err(_) => Err(UNAVAILABLE_MESSAGE.to_string()),
            };
            this.update(cx, |this, cx| this.finish_start(result, cx))
                .ok();
        });
        let frame_task = cx.spawn(async move |this, cx| {
            while let Some(signal) = receiver.recv().await {
                if this
                    .update(cx, |this, cx| this.receive(signal, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        self.session_tasks = vec![start_task, frame_task];
        self.sync_idle_inhibition(cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.session.is_none() {
            return;
        }
        AppState::global(cx).audio_commands.stop();
        self.release(cx);
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let commands = &AppState::global(cx).audio_commands;
        match session.toggle() {
            Some(TransportCommand::Pause) => commands.send(|audio_player| audio_player.pause()),
            Some(TransportCommand::Resume) => commands.send(|audio_player| audio_player.resume()),
            Some(TransportCommand::Restart) => {
                let video = session.video().clone();
                return self.open(video, cx);
            }
            None => return,
        }
        self.sync_idle_inhibition(cx);
        cx.notify();
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if self.is_playing() {
            self.toggle_play(cx);
        }
    }

    pub fn seek(&mut self, position_secs: f32, cx: &mut Context<Self>) {
        let Some(position_secs) = self
            .session
            .as_mut()
            .and_then(|session| session.seek(position_secs))
        else {
            return;
        };
        self.position_generation += 1;
        cx.emit(Seeked { position_secs });
        AppState::global(cx)
            .audio_commands
            .send(move |audio_player| audio_player.seek(position_secs));
        cx.notify();
    }

    pub fn set_maximized(&mut self, is_maximized: bool, cx: &mut Context<Self>) {
        let is_maximized = is_maximized && self.session.is_some();
        if self.is_maximized != is_maximized {
            self.is_maximized = is_maximized;
            cx.notify();
        }
    }

    #[cfg(test)]
    fn frame_slot(&self) -> Option<Arc<FrameSlot>> {
        self.frame_slot.clone()
    }

    fn finish_start(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match result {
            Ok(()) => {
                session.start();
                if session.is_playing() {
                    let task = self.poll_position(cx);
                    self.session_tasks.push(task);
                }
            }
            Err(message) => session.fail(message),
        }
        self.sync_idle_inhibition(cx);
        cx.notify();
    }

    fn receive(&mut self, signal: FrameSignal, cx: &mut Context<Self>) {
        match signal {
            FrameSignal::Frame => {
                let image = self.frame_slot.as_ref().and_then(|slot| slot.take());
                if let Some(image) = image {
                    self.surface
                        .update(cx, |surface, cx| surface.show(image, cx));
                }
            }
            FrameSignal::End => self.end(cx),
        }
    }

    fn end(&mut self, cx: &mut Context<Self>) {
        log::debug!("[video] the stream ended");
        if let Some(session) = self.session.as_mut() {
            session.end();
            self.sync_idle_inhibition(cx);
            cx.notify();
        }
    }

    fn fail(&mut self, message: &str, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut().filter(|session| session.is_running()) else {
            return;
        };
        session.fail(message.to_string());
        self.sync_idle_inhibition(cx);
        cx.notify();
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.session = None;
        self.frame_slot = None;
        self.session_tasks.clear();
        self.is_maximized = false;
        self.surface.update(cx, |surface, cx| surface.clear(cx));
        self.sync_idle_inhibition(cx);
        cx.notify();
    }

    fn sync_idle_inhibition(&self, cx: &mut Context<Self>) {
        let is_playing = self.is_playing();
        MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_video_playing(is_playing, cx));
    }
}
