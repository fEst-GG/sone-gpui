use std::time::{Duration, Instant};

use gpui_kit::*;
use serde::Deserialize;
use tidal_client::tidal_api::{StreamInfo, TidalTrack};

use super::audio_engine::NextTrack;
use super::source::{compute_gain, resolve_stream, PlayableStream};
use super::Player;
use crate::backend::AppState;
use crate::offline::Downloads;

const FAILED_RETRY_DELAY: Duration = Duration::from_secs(10);

pub(super) struct ArmedTrack {
    pub(super) track_id: u64,
    pub(super) qid: u64,
    pub(super) uri: String,
    pub(super) stream_info: StreamInfo,
    pub(super) is_local: bool,
}

#[derive(Default)]
pub(super) struct GaplessSlot {
    pub(super) armed_track: Option<ArmedTrack>,
    requested: Option<(u64, u64)>,
    failed: Option<(u64, u64, Instant)>,
    generation: u64,
    task: Option<Task<()>>,
}

impl GaplessSlot {
    pub(super) fn reset(&mut self) {
        self.armed_track = None;
        self.requested = None;
        self.generation += 1;
        self.task = None;
    }

    #[cfg(test)]
    pub(super) fn armed_track_id(&self) -> Option<u64> {
        self.armed_track
            .as_ref()
            .map(|armed_track| armed_track.track_id)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackAdvanced {
    track_id: u64,
    qid: String,
}

impl Player {
    fn predict_gapless(&self, cx: &App) -> Option<(u64, u64, Option<bool>)> {
        let downloads = Downloads::global(cx);
        let downloads = downloads.read(cx);
        let is_reachable = |track: &TidalTrack| downloads.is_playable(track.id, cx);
        let next = self.model.predict_next(&is_reachable)?;
        Some((next.track.id, next.qid, next.track.offers_hi_res()))
    }

    pub(super) fn refresh_gapless(&mut self, cx: &mut Context<Self>) {
        let is_enabled = self.is_gapless_enabled
            && !self.is_stopped
            && !self.is_starting
            && self.current_track().is_some();
        let Some((track_id, qid, offers_hi_res)) =
            is_enabled.then(|| self.predict_gapless(cx)).flatten()
        else {
            let was_armed = self.gapless.armed_track.is_some();
            self.gapless.reset();
            if was_armed {
                AppState::global(cx).audio_commands.clear_next();
            }
            return;
        };
        let is_armed =
            |armed_track: &ArmedTrack| armed_track.track_id == track_id && armed_track.qid == qid;
        let is_failed = |(id, failed_qid, until): &(u64, u64, Instant)| {
            *id == track_id && *failed_qid == qid && Instant::now() < *until
        };
        if self.gapless.armed_track.as_ref().is_some_and(is_armed)
            || self.gapless.requested == Some((track_id, qid))
            || self.gapless.failed.as_ref().is_some_and(is_failed)
        {
            return;
        }
        self.gapless.generation += 1;
        self.gapless.requested = Some((track_id, qid));
        let generation = self.gapless.generation;
        let state = AppState::global(cx);
        let request = state.spawn(resolve_stream(
            state.tidal_client.clone(),
            Some(state.offline.clone()),
            track_id,
            self.quality_ceiling.clone(),
            offers_hi_res,
            self.can_stream_dash,
        ));
        self.gapless.task = Some(cx.spawn(async move |this, cx| {
            let result = request.await.map_err(|e| e.to_string());
            let result = result.and_then(|result| result.map_err(|e| e.log_safe()));
            this.update(cx, |this, cx| {
                this.arm_gapless(generation, track_id, qid, result, cx)
            })
            .ok();
        }));
    }

    fn arm_gapless(
        &mut self,
        generation: u64,
        track_id: u64,
        qid: u64,
        result: Result<PlayableStream, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.gapless.generation {
            return;
        }
        self.gapless.requested = None;
        let stream = match result {
            Ok(stream) => stream,
            Err(message) => {
                log::warn!("[gapless] track {track_id} was not armed: {message}");
                self.gapless.failed = Some((track_id, qid, Instant::now() + FAILED_RETRY_DELAY));
                if self.gapless.armed_track.take().is_some() {
                    AppState::global(cx).audio_commands.clear_next();
                }
                return;
            }
        };
        let gain = stream.gain(self.model.uses_track_gain(), self.is_normalization_enabled);
        let uri = stream.uri.clone();
        AppState::global(cx).audio_commands.set_next(NextTrack {
            is_dash: stream.is_dash(),
            uri: stream.uri,
            norm_gain: gain.norm_gain,
            track_id,
            qid: qid.to_string(),
            replay_gain: gain.replay_gain,
            peak_amplitude: gain.peak_amplitude,
        });
        self.gapless.failed = None;
        self.gapless.armed_track = Some(ArmedTrack {
            track_id,
            qid,
            uri,
            stream_info: stream.stream_info,
            is_local: stream.is_local,
        });
    }

    pub(super) fn rearm_gapless_gain(&self, cx: &mut Context<Self>) {
        let Some(armed_track) = &self.gapless.armed_track else {
            return;
        };
        let gain = compute_gain(
            &armed_track.stream_info,
            self.model.uses_track_gain(),
            self.is_normalization_enabled,
        );
        AppState::global(cx).audio_commands.set_next(NextTrack {
            is_dash: armed_track.stream_info.manifest.is_some(),
            uri: armed_track.uri.clone(),
            norm_gain: gain.norm_gain,
            track_id: armed_track.track_id,
            qid: armed_track.qid.to_string(),
            replay_gain: gain.replay_gain,
            peak_amplitude: gain.peak_amplitude,
        });
    }

    pub(super) fn handle_gapless_advance(&mut self, payload: &str, cx: &mut Context<Self>) {
        let Ok(advanced) = serde_json::from_str::<TrackAdvanced>(payload) else {
            log::warn!("[gapless] unreadable track-advanced payload: {payload}");
            return;
        };
        let armed_track = self.gapless.armed_track.take();
        self.gapless.reset();
        self.report_finished(cx);
        let qid = advanced.qid.parse().unwrap_or_default();
        match self.model.advance_gapless(qid, advanced.track_id) {
            Some(_) => {
                let armed_track =
                    armed_track.filter(|armed_track| armed_track.track_id == advanced.track_id);
                self.adopt_advanced(armed_track, cx);
            }
            None => self.recover_advance(advanced.track_id, cx),
        }
    }

    fn adopt_advanced(&mut self, armed_track: Option<ArmedTrack>, cx: &mut Context<Self>) {
        self.play_generation += 1;
        self.position_generation += 1;
        AppState::global(cx)
            .audio_commands
            .supersede(self.play_generation);
        self._play_task = None;
        self.position_secs = 0.;
        self.is_starting = false;
        self.is_stopped = false;
        self.pending_stream_info = None;
        let is_local = armed_track
            .as_ref()
            .is_some_and(|armed_track| armed_track.is_local);
        self.stream_info = armed_track.map(|armed_track| armed_track.stream_info);
        self.notify_preview(cx);
        self.is_local_start = is_local;
        self.is_play_reported = false;
        self.is_start_chosen = false;
        self.report_started(cx);
        self.notify_queue_changed(cx);
    }

    fn recover_advance(&mut self, track_id: u64, cx: &mut Context<Self>) {
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request = state.spawn(async move { client.get_track(track_id).await });
        self._play_task = Some(cx.spawn(async move |this, cx| {
            let track = request.await.ok().and_then(|result| result.ok());
            let track = track.and_then(|value| serde_json::from_value::<TidalTrack>(value).ok());
            this.update(cx, |this, cx| {
                if let Some(track) = track {
                    this.model.adopt(track);
                    this.adopt_advanced(None, cx);
                }
            })
            .ok();
        }));
    }
}
