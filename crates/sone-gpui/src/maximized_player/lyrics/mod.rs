mod layout;
mod render;

use std::time::{Duration, Instant};

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::tiers::Tier;
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::DerivedTheme;
use crate::lyrics::{
    find_active_line, find_active_word, read_cached_lyrics, request_lyrics, LrcLine, Lyrics,
    LyricsUpdate, PositionClock,
};
use crate::now_playing::{LineAnimation, Look};
use crate::playback::{Player, PositionChanged, Seeked};
use layout::RowLayout;

const TICK_INTERVAL: Duration = Duration::from_millis(50);
const SCROLL_DURATION: Duration = Duration::from_millis(400);
const PAST_ALPHA: f32 = 0.3;
const FUTURE_ALPHA: f32 = 0.4;

enum Content {
    Loading,
    Missing,
    Failed,
    Ready(Lyrics),
}

pub struct MaximizedLyrics {
    player: Entity<Player>,
    track_id: Option<u64>,
    duration_secs: f32,
    content: Content,
    clock: PositionClock,
    active: Option<usize>,
    active_word: Option<usize>,
    animations: Vec<LineAnimation>,
    layout: Option<RowLayout>,
    scroll_top: Transition,
    request: Option<Task<()>>,
    _tick: Task<()>,
    _player_observation: Subscription,
    _position_subscription: Subscription,
    _seek_subscription: Subscription,
}

impl MaximizedLyrics {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let (position_secs, is_running) = {
            let player = player.read(cx);
            (player.position_secs(), player.is_position_running())
        };
        let mut view = Self {
            track_id: None,
            duration_secs: 0.,
            content: Content::Loading,
            clock: PositionClock::new(position_secs, is_running, cx.background_executor().now()),
            active: None,
            active_word: None,
            animations: Vec::new(),
            layout: None,
            scroll_top: Transition::new(0., SCROLL_DURATION, Curve::InOut),
            request: None,
            _tick: cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(TICK_INTERVAL).await;
                if this
                    .update(cx, |this, cx| this.tick(cx.background_executor().now(), cx))
                    .is_err()
                {
                    break;
                }
            }),
            _player_observation: cx.observe(&player, |this, _, cx| {
                this.follow_track(cx);
                this.sync_clock(cx.background_executor().now(), cx);
            }),
            _position_subscription: cx.subscribe(&player, |this, _, _: &PositionChanged, cx| {
                this.sync_clock(cx.background_executor().now(), cx);
            }),
            _seek_subscription: cx.subscribe(&player, |this, _, event: &Seeked, cx| {
                let now = cx.background_executor().now();
                this.clock.reanchor(event.position_secs, now);
                this.sync_clock(now, cx);
                this.update_active(now, cx);
            }),
            player,
        };
        view.follow_track(cx);
        view
    }

    fn lines(&self) -> &[LrcLine] {
        match &self.content {
            Content::Ready(lyrics) => &lyrics.lines,
            _ => &[],
        }
    }

    fn follow_track(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.player.read(cx).current_track().cloned() else {
            return;
        };
        let (id, duration) = (track.id, track.duration);
        if self.track_id == Some(id) {
            return;
        }
        self.track_id = Some(id);
        self.duration_secs = duration as f32;
        let (position_secs, is_running) = {
            let player = self.player.read(cx);
            (player.position_secs(), player.is_position_running())
        };
        let now = cx.background_executor().now();
        self.clock = PositionClock::new(position_secs, is_running, now);
        self.active = None;
        self.active_word = None;
        self.animations.clear();
        self.layout = None;
        self.scroll_top = Transition::new(0., SCROLL_DURATION, Curve::InOut);
        self.request = None;
        self.content = Content::Loading;
        if let Some(lyrics) = read_cached_lyrics(id, cx) {
            self.show(lyrics, cx);
            if matches!(self.content, Content::Loading) {
                self.content = Content::Missing;
            }
            return;
        }
        self.start_request(id, &track, cx);
    }

    fn start_request(&mut self, id: u64, track: &TidalTrack, cx: &mut Context<Self>) {
        let mut updates = request_lyrics(track, cx);
        self.request = Some(cx.spawn(async move |this, cx| {
            while let Some(update) = updates.recv().await {
                let is_current = this.update(cx, |this, cx| {
                    let is_current = this.track_id == Some(id);
                    if is_current {
                        match update {
                            LyricsUpdate::Found(lyrics) => this.show(lyrics, cx),
                            LyricsUpdate::Failed => {
                                this.content = Content::Failed;
                                cx.notify();
                            }
                        }
                    }
                    is_current
                });
                if !is_current.unwrap_or(false) {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                if this.track_id == Some(id) && matches!(this.content, Content::Loading) {
                    this.content = Content::Missing;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.player.read(cx).current_track().cloned() else {
            return;
        };
        if !matches!(self.content, Content::Failed) {
            return;
        }
        self.content = Content::Loading;
        self.start_request(track.id, &track, cx);
        cx.notify();
    }

    fn show(&mut self, lyrics: Lyrics, cx: &mut Context<Self>) {
        let current = match &self.content {
            Content::Ready(current) => current.quality(),
            _ => None,
        };
        if lyrics.quality() <= current || lyrics.lines.is_empty() {
            return;
        }
        self.content = Content::Ready(lyrics);
        self.animations.clear();
        self.layout = None;
        self.active = None;
        self.active_word = None;
        self.refresh_active(cx.background_executor().now(), cx);
        cx.notify();
    }

    fn sync_clock(&mut self, now: Instant, cx: &mut Context<Self>) {
        let (position_secs, is_running) = {
            let player = self.player.read(cx);
            (player.position_secs(), player.is_position_running())
        };
        self.clock.sync(position_secs, is_running, now);
    }

    pub(super) fn tick(&mut self, now: Instant, cx: &mut Context<Self>) {
        self.sync_clock(now, cx);
        self.update_active(now, cx);
    }

    fn update_active(&mut self, now: Instant, cx: &mut Context<Self>) {
        if !self.player.read(cx).is_position_running() {
            return;
        }
        self.refresh_active(now, cx);
    }

    fn refresh_active(&mut self, now: Instant, cx: &mut Context<Self>) {
        let position_secs = match self.duration_secs > 0. {
            true => self.clock.position_secs(now).min(self.duration_secs),
            false => self.clock.position_secs(now),
        };
        let active = find_active_line(self.lines(), position_secs);
        let active_word = active
            .and_then(|index| self.lines().get(index))
            .and_then(|line| find_active_word(&line.words, position_secs));
        if active == self.active {
            if active_word != self.active_word {
                self.active_word = active_word;
                cx.notify();
            }
            return;
        }
        self.active = active;
        self.active_word = active_word;
        if let (Some(index), Some(layout)) = (active, &self.layout) {
            self.scroll_top
                .retarget(layout.scroll_top_for(index), Motion::read(cx), now);
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn first_line_text(&self) -> Option<String> {
        self.lines().first().map(|line| line.text.clone())
    }

    #[cfg(test)]
    pub(super) fn active_line(&self) -> Option<usize> {
        self.active
    }

    #[cfg(test)]
    pub(super) fn active_word(&self) -> Option<usize> {
        self.active_word
    }

    pub(super) fn look_of(&self, index: usize, theme: &DerivedTheme) -> Look {
        let alpha = match self.active {
            Some(active) if active == index => 1.,
            Some(active) if index < active => PAST_ALPHA,
            _ => FUTURE_ALPHA,
        };
        Look {
            growth: 0.,
            color: theme.text_primary.alpha(alpha),
        }
    }

    pub fn tier_of(window: &Window) -> Tier {
        Tier::for_width(window.viewport_size().width.into())
    }
}
