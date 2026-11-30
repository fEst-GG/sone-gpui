mod layout;
mod lines;
mod scroll;
mod states;
mod style;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use crate::appearance::{DerivedTheme, ScrollGutter};
use crate::lyrics::{
    find_active_line, find_active_word, read_cached_lyrics, request_lyrics, LrcLine, Lyrics,
    LyricsQuality, LyricsUpdate, PositionClock,
};
use crate::navigation::ViewSelected;
use crate::pages::measure::MeasuredSize;
use crate::playback::{Player, PositionChanged, Seeked};
use crate::smooth_scroll::SmoothScroll;
use layout::LyricsLayout;
use scroll::AutoScroll;
pub(crate) use style::{LineAnimation, Look};

const TICK_INTERVAL: Duration = Duration::from_millis(50);

enum Content {
    Loading,
    Missing,
    Failed,
    Ready(Lyrics),
}

pub struct LyricsView {
    player: Entity<Player>,
    track_id: Option<u64>,
    duration_secs: f32,
    content: Content,
    clock: PositionClock,
    active: Option<usize>,
    active_word: Option<usize>,
    animations: Vec<LineAnimation>,
    layout: Option<LyricsLayout>,
    viewport: Size<Pixels>,
    area: MeasuredSize,
    scroll_handle: ScrollHandle,
    smooth_scroll: SmoothScroll,
    gutter: ScrollGutter,
    scroll: AutoScroll,
    is_scroll_wanted: bool,
    request: Option<Task<()>>,
    _tick: Task<()>,
    _player_observation: Subscription,
    _position_subscription: Subscription,
    _seek_subscription: Subscription,
}

impl EventEmitter<ViewSelected> for LyricsView {}

impl LyricsView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let scroll_handle = ScrollHandle::new();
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
            viewport: Size::default(),
            area: MeasuredSize::default(),
            smooth_scroll: SmoothScroll::new(&scroll_handle),
            gutter: ScrollGutter::default(),
            scroll_handle,
            scroll: AutoScroll::new(),
            is_scroll_wanted: false,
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
                this.update_active(true, now, cx);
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
        self.gutter.unpin();
        self.duration_secs = duration as f32;
        let (position_secs, is_running) = {
            let player = self.player.read(cx);
            (player.position_secs(), player.is_position_running())
        };
        self.clock = PositionClock::new(position_secs, is_running, cx.background_executor().now());
        self.active = None;
        self.active_word = None;
        self.animations.clear();
        self.layout = None;
        self.scroll.reset();
        self.is_scroll_wanted = false;
        self.scroll_handle.set_offset(point(px(0.), px(0.)));
        self.request = None;
        self.content = Content::Loading;
        if let Some(lyrics) = read_cached_lyrics(id, cx) {
            self.show(lyrics, cx);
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
        if lyrics.quality().is_none() || lyrics.quality() <= current {
            if current.is_none() && lyrics.is_empty() {
                self.content = Content::Missing;
                cx.notify();
            }
            return;
        }
        if current == Some(LyricsQuality::Plain) {
            self.scroll_handle.set_offset(point(px(0.), px(0.)));
            self.scroll.reset();
        }
        self.content = Content::Ready(lyrics);
        self.animations.clear();
        self.layout = None;
        if current.is_some() {
            self.active = None;
            self.active_word = None;
            self.update_active(true, cx.background_executor().now(), cx);
        }
        cx.notify();
    }

    fn sync_clock(&mut self, now: Instant, cx: &mut Context<Self>) {
        let (position_secs, is_running) = {
            let player = self.player.read(cx);
            (player.position_secs(), player.is_position_running())
        };
        self.clock.sync(position_secs, is_running, now);
    }

    fn tick(&mut self, now: Instant, cx: &mut Context<Self>) {
        self.sync_clock(now, cx);
        self.update_active(false, now, cx);
    }

    fn update_active(&mut self, is_forced: bool, now: Instant, cx: &mut Context<Self>) {
        let is_running = self.player.read(cx).is_position_running();
        if !is_forced && !is_running {
            return;
        }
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
        self.is_scroll_wanted = true;
        cx.notify();
    }
}

impl LyricsView {
    pub(super) fn seek_to_line(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(time_secs) = self.lines().get(index).map(|line| line.time_secs) else {
            return;
        };
        self.player
            .update(cx, |player, cx| player.seek(time_secs, cx));
        let now = cx.background_executor().now();
        let position_secs = self.player.read(cx).position_secs();
        if position_secs == time_secs {
            self.clock.reanchor(position_secs, now);
        }
        self.sync_clock(now, cx);
        self.update_active(true, now, cx);
        self.resume_following(cx);
    }

    fn resume_following(&mut self, cx: &mut Context<Self>) {
        self.scroll
            .resume(-f32::from(self.scroll_handle.offset().y));
        self.is_scroll_wanted = true;
        cx.notify();
    }
}

impl Render for LyricsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let content = match &self.content {
            Content::Loading => states::render_skeleton(&theme).into_any_element(),
            Content::Missing => states::render_empty().into_any_element(),
            Content::Failed => states::render_failed(cx.listener(|this, _, _, cx| this.retry(cx)))
                .into_any_element(),
            Content::Ready(lyrics) if lyrics.lines.is_empty() => {
                return self.render_plain_area(&theme).into_any_element()
            }
            Content::Ready(_) => return self.render_synced_area(&theme, window, cx),
        };
        div()
            .size_full()
            .overflow_hidden()
            .pl_6()
            .py_4()
            .child(content)
            .into_any_element()
    }
}
