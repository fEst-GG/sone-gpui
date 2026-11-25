mod layout;
mod render;

use std::time::{Duration, Instant};

use gpui_kit::*;

use super::tiers::Tier;
use crate::appearance::{ease_in_out, DerivedTheme};
use crate::backend::AppState;
use crate::lyrics::{fetch_lyrics, find_active_line, LrcLine, Lyrics, LyricsCache, PositionClock};
use crate::now_playing::{LineAnimation, Look, Transition};
use crate::playback::{Player, PositionChanged, Seeked};
use layout::RowLayout;

const TICK_INTERVAL: Duration = Duration::from_millis(50);
const SCROLL_DURATION: Duration = Duration::from_millis(400);
const PAST_ALPHA: f32 = 0.3;
const FUTURE_ALPHA: f32 = 0.4;

enum Content {
    Loading,
    Missing,
    Ready(Lyrics),
}

pub struct MaximizedLyrics {
    player: Entity<Player>,
    track_id: Option<u64>,
    duration_secs: f32,
    content: Content,
    clock: PositionClock,
    active: Option<usize>,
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
            clock: PositionClock::new(position_secs, is_running, Instant::now()),
            active: None,
            animations: Vec::new(),
            layout: None,
            scroll_top: Transition::new(0., SCROLL_DURATION, ease_in_out),
            request: None,
            _tick: cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(TICK_INTERVAL).await;
                if this
                    .update(cx, |this, cx| this.tick(Instant::now(), cx))
                    .is_err()
                {
                    break;
                }
            }),
            _player_observation: cx.observe(&player, |this, _, cx| {
                this.follow_track(cx);
                this.sync_clock(Instant::now(), cx);
            }),
            _position_subscription: cx.subscribe(&player, |this, _, _: &PositionChanged, cx| {
                this.sync_clock(Instant::now(), cx);
            }),
            _seek_subscription: cx.subscribe(&player, |this, _, event: &Seeked, cx| {
                let now = Instant::now();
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
        let Some((id, duration)) = self
            .player
            .read(cx)
            .current_track()
            .map(|track| (track.id, track.duration))
        else {
            return;
        };
        if self.track_id == Some(id) {
            return;
        }
        self.track_id = Some(id);
        self.duration_secs = duration as f32;
        let (position_secs, is_running) = {
            let player = self.player.read(cx);
            (player.position_secs(), player.is_position_running())
        };
        let now = Instant::now();
        self.clock = PositionClock::new(position_secs, is_running, now);
        self.active = None;
        self.animations.clear();
        self.layout = None;
        self.scroll_top = Transition::new(0., SCROLL_DURATION, ease_in_out);
        self.request = None;
        if let Some(lyrics) = LyricsCache::read(id, cx) {
            self.show(lyrics, cx);
            return;
        }
        self.content = Content::Loading;
        let state = AppState::global(cx);
        let request = state.spawn(fetch_lyrics(state.tidal_client.clone(), id));
        self.request = Some(cx.spawn(async move |this, cx| {
            let lyrics = request.await.ok().and_then(Result::ok);
            this.update(cx, |this, cx| {
                if this.track_id != Some(id) {
                    return;
                }
                match lyrics {
                    Some(lyrics) => {
                        LyricsCache::store(id, lyrics.clone(), cx);
                        this.show(lyrics, cx);
                    }
                    None => this.content = Content::Missing,
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn show(&mut self, lyrics: Lyrics, cx: &mut Context<Self>) {
        self.animations.clear();
        self.content = match lyrics.lines.is_empty() {
            true => Content::Missing,
            false => Content::Ready(lyrics),
        };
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
        let position_secs = match self.duration_secs > 0. {
            true => self.clock.position_secs(now).min(self.duration_secs),
            false => self.clock.position_secs(now),
        };
        let active = find_active_line(self.lines(), position_secs);
        if active == self.active {
            return;
        }
        self.active = active;
        if let (Some(index), Some(layout)) = (active, &self.layout) {
            self.scroll_top.retarget(layout.scroll_top_for(index), now);
        }
        cx.notify();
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
