use std::time::{Duration, Instant};

use gpui_kit::*;

use super::transition::Transition;
use crate::appearance::{ease_drawer, ease_standard};
use crate::window_layout::AdaptiveLayout;

const SLIDE_DURATION: Duration = Duration::from_millis(250);
const BACKDROP_DURATION: Duration = Duration::from_millis(200);
const HIDE_DELAY: Duration = BACKDROP_DURATION;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerTab {
    NowPlaying,
    Queue,
    Suggested,
    Lyrics,
    Credits,
}

impl DrawerTab {
    const DESKTOP: [Self; 4] = [Self::Queue, Self::Suggested, Self::Lyrics, Self::Credits];
    const MOBILE: [Self; 5] = [
        Self::NowPlaying,
        Self::Queue,
        Self::Suggested,
        Self::Lyrics,
        Self::Credits,
    ];

    pub fn tabs_for(is_mobile: bool) -> &'static [Self] {
        match is_mobile {
            true => &Self::MOBILE,
            false => &Self::DESKTOP,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NowPlaying => "Now playing",
            Self::Queue => "Play queue",
            Self::Suggested => "Suggested tracks",
            Self::Lyrics => "Lyrics",
            Self::Credits => "Credits",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::NowPlaying => "icons/music.svg",
            Self::Queue => "icons/list-music.svg",
            Self::Suggested => "icons/sparkles.svg",
            Self::Lyrics => "icons/mic-vocal.svg",
            Self::Credits => "icons/users.svg",
        }
    }
}

pub struct Drawer {
    is_open: bool,
    tab: DrawerTab,
    closed_at: Option<Instant>,
    slide: Transition,
    backdrop: Transition,
}

struct GlobalDrawer(Entity<Drawer>);

impl Global for GlobalDrawer {}

impl Drawer {
    pub fn init(cx: &mut App) {
        let drawer = cx.new(|_| Self {
            is_open: false,
            tab: DrawerTab::Queue,
            closed_at: None,
            slide: Transition::new(0., SLIDE_DURATION, ease_drawer),
            backdrop: Transition::new(0., BACKDROP_DURATION, ease_standard),
        });
        cx.set_global(GlobalDrawer(drawer));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalDrawer>().0.clone()
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn tab(&self, cx: &App) -> DrawerTab {
        match self.tab {
            DrawerTab::NowPlaying if !AdaptiveLayout::uses_mobile_shell(cx) => DrawerTab::Queue,
            tab => tab,
        }
    }

    pub fn is_shown(&self, now: Instant) -> bool {
        self.is_open
            || self
                .closed_at
                .is_some_and(|closed_at| now.saturating_duration_since(closed_at) < HIDE_DELAY)
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.slide.is_running(now) || self.backdrop.is_running(now)
    }

    pub fn slide_progress(&self, now: Instant) -> f32 {
        self.slide.value(now)
    }

    pub fn backdrop_opacity(&self, now: Instant) -> f32 {
        self.backdrop.value(now)
    }

    pub fn set_open(&mut self, is_open: bool, cx: &mut Context<Self>) {
        if self.is_open == is_open {
            return;
        }
        let now = Instant::now();
        self.is_open = is_open;
        self.closed_at = (!is_open).then_some(now);
        let target = f32::from(u8::from(is_open));
        self.slide.retarget(target, now);
        self.backdrop.retarget(target, now);
        cx.notify();
    }

    #[cfg(test)]
    pub fn hold_slide(&mut self, progress: f32, cx: &mut Context<Self>) {
        self.slide = Transition::new(progress, SLIDE_DURATION, ease_drawer);
        cx.notify();
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.set_open(!self.is_open, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.set_open(false, cx);
    }

    pub fn select_tab(&mut self, tab: DrawerTab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            cx.notify();
        }
    }

    pub fn toggle_tab(&mut self, tab: DrawerTab, cx: &mut Context<Self>) {
        if self.is_open && self.tab(cx) == tab {
            self.set_open(false, cx);
            return;
        }
        self.select_tab(tab, cx);
        self.set_open(true, cx);
    }
}
