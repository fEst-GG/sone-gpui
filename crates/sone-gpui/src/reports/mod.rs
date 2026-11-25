mod command;
mod outbox;
#[cfg(test)]
mod play_reporting_tests;
#[cfg(test)]
mod scrobbler_tests;
mod services;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
mod tokens;
mod worker;
#[cfg(test)]
mod worker_tests;

use gpui_kit::*;
use sone_core::now_secs;
use tidal_client::settings::Settings;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio::sync::oneshot;

pub(crate) use command::format_stream_quality;
#[cfg(test)]
pub use command::ScrobblerStatus;
pub use command::{NewScrobbler, ReportCommand, ScrobblerOverview, StartReport};
pub use services::{AudioscrobblerEndpoint, DiscordSink, ReportNotice};

use crate::backend::AppState;
use crate::collection::Library;
use crate::playback::{PlayEvent, Player, PositionChanged, Seeked};
use crate::toast::{ToastKind, Toaster};
use services::build_services;
use worker::{ServiceReports, WorkerContext};

pub trait ReportSink: 'static {
    fn send(&self, command: ReportCommand);
}

pub struct PlayReports {
    sink: Box<dyn ReportSink>,
    is_offline_play: bool,
    was_unreachable: bool,
    _notice_task: Task<()>,
    _subscriptions: [Subscription; 5],
}

struct ActiveReports(#[allow(dead_code)] Entity<PlayReports>);

impl Global for ActiveReports {}

impl PlayReports {
    pub fn init(player: Entity<Player>, settings: &Settings, cx: &mut App) {
        let (notices, notice_receiver) = unbounded_channel();
        let state = AppState::global(cx);
        let services = build_services(settings, state, notices);
        let (sink, commands) = ServiceReports::channel();
        let context = WorkerContext {
            services,
            settings: settings.clone(),
            settings_file: state.settings_file.clone(),
            http: state.http.clone(),
        };
        drop(state.spawn_detached(worker::run(context, commands)));
        let reports = Self::with_sink(Box::new(sink), notice_receiver, player, cx);
        Self::activate(reports, cx);
    }

    pub(crate) fn with_sink(
        sink: Box<dyn ReportSink>,
        notices: UnboundedReceiver<ReportNotice>,
        player: Entity<Player>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let notice_task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                let mut notices = notices;
                while let Some(notice) = notices.recv().await {
                    if this.update(cx, |_, cx| show_notice(notice, cx)).is_err() {
                        break;
                    }
                }
            });
            let library = Library::global(cx);
            let subscriptions = [
                cx.subscribe(&player, |this, _, event: &PlayEvent, cx| {
                    this.handle_event(event, cx)
                }),
                cx.subscribe(&player, |this, _, _: &PositionChanged, _| {
                    if this.is_offline_play {
                        this.sink.send(ReportCommand::Checkpoint);
                    }
                }),
                cx.observe(&library, |this, library, cx| {
                    let is_unreachable = library.read(cx).is_unreachable();
                    if this.was_unreachable && !is_unreachable {
                        this.sink.send(ReportCommand::Drain);
                    }
                    this.was_unreachable = is_unreachable;
                }),
                cx.subscribe(&player, |this, _, event: &Seeked, _| {
                    let position_secs = f64::from(event.position_secs);
                    this.sink.send(ReportCommand::Seeked { position_secs });
                }),
                cx.on_app_quit(|this, _| {
                    let (done, finished) = oneshot::channel();
                    this.sink.send(ReportCommand::Quit(done));
                    async move {
                        let _ = finished.await;
                    }
                }),
            ];
            Self {
                sink,
                is_offline_play: false,
                was_unreachable: library.read(cx).is_unreachable(),
                _notice_task: notice_task,
                _subscriptions: subscriptions,
            }
        })
    }

    pub fn send(command: ReportCommand, cx: &App) {
        if let Some(active) = cx.try_global::<ActiveReports>() {
            active.0.read(cx).sink.send(command);
        }
    }

    pub(crate) fn activate(reports: Entity<Self>, cx: &mut App) {
        cx.set_global(ActiveReports(reports));
    }

    pub fn restore_session(cx: &App) {
        if let Some(active) = cx.try_global::<ActiveReports>() {
            active.0.read(cx).sink.send(ReportCommand::SignedIn);
        }
    }

    fn handle_event(&mut self, event: &PlayEvent, cx: &App) {
        let is_unreachable = Library::global(cx).read(cx).is_unreachable();
        let was_offline = self.is_offline_play;
        let command = match event {
            PlayEvent::Started(start) => {
                self.is_offline_play = start.is_local && is_unreachable;
                let play = StartReport::new(start, now_secs() as i64, self.is_offline_play);
                ReportCommand::Started(Box::new(play))
            }
            PlayEvent::Paused { position_secs } => ReportCommand::Paused {
                position_secs: f64::from(*position_secs),
            },
            PlayEvent::Resumed { position_secs } => ReportCommand::Resumed {
                position_secs: f64::from(*position_secs),
            },
            PlayEvent::Finished => ReportCommand::Finished,
            PlayEvent::Stopped => {
                self.is_offline_play = false;
                ReportCommand::Stopped
            }
            PlayEvent::SignedOut => {
                self.is_offline_play = false;
                ReportCommand::SignedOut
            }
            PlayEvent::SessionEnded => {
                self.is_offline_play = false;
                ReportCommand::SessionEnded
            }
        };
        self.sink.send(command);
        let is_closing = matches!(event, PlayEvent::Started(_) | PlayEvent::Stopped);
        if is_closing && was_offline && !is_unreachable {
            self.sink.send(ReportCommand::Drain);
        }
    }
}

fn show_notice(notice: ReportNotice, cx: &mut App) {
    let ReportNotice::AuthError(provider) = notice;
    let name = match provider.as_str() {
        "lastfm" => "Last.fm",
        "listenbrainz" => "ListenBrainz",
        "librefm" => "Libre.fm",
        other => other,
    };
    let message = format!("{name} session expired — reconnect in Scrobbling settings");
    Toaster::show(message, ToastKind::Error, cx);
}
