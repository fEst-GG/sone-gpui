use std::time::Duration;

use gpui_kit::*;
use sone_core::SoneError;

use super::model::{AdvanceOptions, Rollback};
use super::Player;
use crate::backend::AppState;
use crate::toast::{ToastKind, Toaster};

pub(super) const DEVICE_BUSY: &str = "device_busy";
pub(super) const DEVICE_MAX_RETRIES: u8 = 10;
const DEVICE_RETRY_DELAY: Duration = Duration::from_millis(500);
const DEFAULT_RETRY_AFTER_SECS: u64 = 5;

fn retry_after_secs(error: &SoneError) -> Option<u64> {
    let SoneError::Api { body, .. } = error else {
        return None;
    };
    serde_json::from_str::<serde_json::Value>(body)
        .ok()?
        .get("retryAfterSecs")?
        .as_u64()
}

fn describe_start_error(error: &SoneError) -> Option<String> {
    match error {
        SoneError::ProxyBlocked { reason } => Some(reason.clone()),
        error if error.is_network() => None,
        SoneError::Audio(message) if message == DEVICE_BUSY => {
            Some("Audio device is busy — close other apps using it".into())
        }
        _ => Some("Playback failed".into()),
    }
}

impl Player {
    pub(super) fn fail_start(&mut self, track_id: u64, error: &SoneError, cx: &mut Context<Self>) {
        log::error!(
            "[playback] track {track_id} did not start: {}",
            error.log_safe()
        );
        let position_secs = self.resume_position_secs.unwrap_or(0.);
        if self.replay_from_network(position_secs, cx) {
            return;
        }
        if error.is_rate_limited() {
            self.resume_after_rate_limit(error, cx);
            return;
        }
        if error.is_terminal_unplayable() {
            self.skip_unplayable(cx);
            return;
        }
        if let Some(message) = describe_start_error(error) {
            Toaster::show(message, ToastKind::Error, cx);
        }
        self.roll_back_start(cx);
    }

    fn skip_unplayable(&mut self, cx: &mut Context<Self>) {
        self.model.mark_current_failed();
        if self.model.record_failure() {
            let message = "Multiple tracks failed to play — stopped";
            Toaster::show(message, ToastKind::Error, cx);
            self.stop(cx);
            return;
        }
        self.advance(AdvanceOptions::default(), cx);
    }

    fn roll_back_start(&mut self, cx: &mut Context<Self>) -> Rollback {
        let rollback = self.model.roll_back_play();
        self.position_secs = self.resume_position_secs.unwrap_or(0.);
        self.interrupt(cx);
        self.notify_queue_changed(cx);
        rollback
    }

    fn resume_after_rate_limit(&mut self, error: &SoneError, cx: &mut Context<Self>) {
        let wait_secs = retry_after_secs(error).unwrap_or(DEFAULT_RETRY_AFTER_SECS) + 1;
        let rollback = self.roll_back_start(cx);
        self.held_qid = match rollback {
            Rollback::RestoredManual => self.model.manual().first().map(|entry| entry.qid),
            _ => None,
        };
        if matches!(rollback, Rollback::Reverted) {
            let message = format!("Too many requests — try again in {}s", wait_secs - 1);
            Toaster::show(message, ToastKind::Info, cx);
            return;
        }
        let message = format!("Too many requests — resuming in {wait_secs}s");
        Toaster::show(message, ToastKind::Info, cx);
        let generation = self.play_generation;
        self.resume_task = Some(cx.spawn(async move |this, cx| {
            let wait = Duration::from_secs(wait_secs);
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                if this.play_generation != generation {
                    return;
                }
                this.resume_task = None;
                match rollback {
                    Rollback::InPlace => {
                        this.should_keep_play = true;
                        this.start_current(true, cx);
                    }
                    Rollback::RestoredManual | Rollback::Reverted => this.advance(
                        AdvanceOptions {
                            is_explicit: true,
                            ..AdvanceOptions::default()
                        },
                        cx,
                    ),
                    Rollback::RestoredContext => this.advance(
                        AdvanceOptions {
                            is_explicit: true,
                            is_context_first: true,
                        },
                        cx,
                    ),
                    Rollback::Direct(entry) => {
                        this.model.commit_play(entry, true);
                        this.start_current(true, cx);
                        this.notify_queue_changed(cx);
                    }
                }
            })
            .ok();
        }));
    }

    pub(super) fn retry_busy_device(&mut self, generation: u64, cx: &mut Context<Self>) -> bool {
        let Some((uri, norm_gain)) = self.play_request.clone() else {
            return false;
        };
        if self.device_busy_retries >= DEVICE_MAX_RETRIES {
            return false;
        }
        self.device_busy_retries += 1;
        if self.device_busy_retries == 1 {
            Toaster::show("Preparing exclusive audio…", ToastKind::Info, cx);
        }
        self.retry_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEVICE_RETRY_DELAY).await;
            this.update(cx, |this, cx| {
                if this.play_generation == generation && this.is_starting {
                    AppState::global(cx).audio_commands.play(
                        generation,
                        uri,
                        norm_gain,
                        this.resume_position_secs,
                    );
                }
            })
            .ok();
        }));
        true
    }
}
