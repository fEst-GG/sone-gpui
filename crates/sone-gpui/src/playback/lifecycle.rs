use std::rc::Rc;

use gpui_kit::Context;
use tidal_client::tidal_api::{StreamInfo, TidalTrack};

use super::{PlaybackSource, Player};

pub struct PlayStart {
    pub track: TidalTrack,
    pub source: Option<PlaybackSource>,
    pub is_local: bool,
    pub stream_info: Option<StreamInfo>,
    pub is_chosen_by_user: bool,
}

#[derive(Clone)]
pub enum PlayEvent {
    Started(Rc<PlayStart>),
    Paused {
        position_secs: f32,
    },
    Resumed {
        position_secs: f32,
    },
    Finished,
    Stopped,
    #[cfg_attr(not(test), expect(dead_code))]
    SignedOut,
    SessionEnded,
}

impl Player {
    pub(super) fn report_started(&mut self, cx: &mut Context<Self>) {
        if self.is_play_reported {
            self.report_toggled(cx);
            return;
        }
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        self.is_play_reported = true;
        let start = PlayStart {
            track,
            source: self.source().cloned(),
            is_local: self.is_local_start,
            stream_info: self.stream_info.clone(),
            is_chosen_by_user: std::mem::replace(&mut self.is_start_chosen, true),
        };
        cx.emit(PlayEvent::Started(Rc::new(start)));
        if !self.is_playing {
            self.report_toggled(cx);
        }
    }

    pub(super) fn report_toggled(&self, cx: &mut Context<Self>) {
        if !self.is_play_reported || self.is_starting {
            return;
        }
        let position_secs = self.position_secs;
        cx.emit(match self.is_playing {
            true => PlayEvent::Resumed { position_secs },
            false => PlayEvent::Paused { position_secs },
        });
    }

    pub(super) fn report_finished(&self, cx: &mut Context<Self>) {
        if self.is_play_reported {
            cx.emit(PlayEvent::Finished);
        }
    }

    pub(super) fn report_stopped(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_play_reported) {
            cx.emit(PlayEvent::Stopped);
        }
    }

    pub(super) fn report_session_ended(&mut self, cx: &mut Context<Self>) {
        self.is_play_reported = false;
        cx.emit(PlayEvent::SessionEnded);
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub(super) fn report_signed_out(&mut self, cx: &mut Context<Self>) {
        self.is_play_reported = false;
        cx.emit(PlayEvent::SignedOut);
    }
}
