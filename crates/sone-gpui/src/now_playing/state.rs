use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::animation::{Curve, Motion, Transition};
use crate::window_layout::AdaptiveLayout;

const SLIDE_DURATION: Duration = Duration::from_millis(250);
const BACKDROP_DURATION: Duration = Duration::from_millis(200);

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
            slide: Transition::new(0., SLIDE_DURATION, Curve::Drawer),
            backdrop: Transition::new(0., BACKDROP_DURATION, Curve::Standard),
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
        self.is_open || self.is_animating(now)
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
        let now = cx.background_executor().now();
        self.is_open = is_open;
        let target = f32::from(u8::from(is_open));
        let motion = Motion::read(cx);
        self.slide.retarget(target, motion, now);
        self.backdrop.retarget(target, motion, now);
        cx.notify();
    }

    #[cfg(test)]
    pub fn hold_slide(&mut self, progress: f32, cx: &mut Context<Self>) {
        self.slide = Transition::new(progress, SLIDE_DURATION, Curve::Drawer);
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use gpui_kit::{Entity, TestAppContext};
    use tidal_client::settings::{MotionCharacter, MotionSettings};

    use super::Drawer;
    use crate::animation::Motion;

    fn open_drawer(settings: MotionSettings, cx: &mut TestAppContext) -> (Instant, Entity<Drawer>) {
        cx.update(|cx| {
            Drawer::init(cx);
            Motion::apply(settings, cx);
        });
        let opened_at = Instant::now();
        let drawer = cx.update(|cx| Drawer::global(cx));
        drawer.update(cx, |drawer, cx| drawer.set_open(true, cx));
        (opened_at, drawer)
    }

    fn read_slide_at(drawer: &Entity<Drawer>, at: Instant, cx: &mut TestAppContext) -> f32 {
        drawer.read_with(cx, |drawer, _| drawer.slide_progress(at))
    }

    fn measure_peak_slide(
        drawer: &Entity<Drawer>,
        opened_at: Instant,
        cx: &mut TestAppContext,
    ) -> f32 {
        (0..=140)
            .map(|step| read_slide_at(drawer, opened_at + Duration::from_millis(step * 5), cx))
            .fold(0., f32::max)
    }

    #[gpui_kit::test]
    fn the_drawer_slide_follows_the_motion_duration(cx: &mut TestAppContext) {
        let settings = MotionSettings {
            duration_ms: 500,
            ..MotionSettings::default()
        };
        let (opened_at, drawer) = open_drawer(settings, cx);

        assert!(read_slide_at(&drawer, opened_at + Duration::from_millis(400), cx) < 0.999);
        let later_at = opened_at + Duration::from_millis(600);
        assert!(drawer.read_with(cx, |drawer, _| drawer.is_animating(later_at)));
        assert_eq!(
            read_slide_at(&drawer, opened_at + Duration::from_millis(700), cx),
            1.
        );
        assert!(measure_peak_slide(&drawer, opened_at, cx) <= 1.);
    }

    #[gpui_kit::test]
    fn the_drawer_opens_and_hides_at_once_at_zero_duration(cx: &mut TestAppContext) {
        let settings = MotionSettings {
            duration_ms: 0,
            ..MotionSettings::default()
        };
        let (opened_at, drawer) = open_drawer(settings, cx);
        assert_eq!(read_slide_at(&drawer, opened_at, cx), 1.);

        drawer.update(cx, |drawer, cx| drawer.set_open(false, cx));

        assert!(!drawer.read_with(cx, |drawer, _| drawer.is_shown(Instant::now())));
    }

    #[gpui_kit::test]
    fn a_closing_drawer_stays_shown_until_its_slide_ends(cx: &mut TestAppContext) {
        let settings = MotionSettings {
            duration_ms: 500,
            ..MotionSettings::default()
        };
        let (_, drawer) = open_drawer(settings, cx);
        let closed_at = Instant::now();
        drawer.update(cx, |drawer, cx| drawer.set_open(false, cx));

        let is_shown_at = |millis, cx: &mut TestAppContext| {
            let at = closed_at + Duration::from_millis(millis);
            drawer.read_with(cx, |drawer, _| drawer.is_shown(at))
        };
        assert!(is_shown_at(550, cx));
        assert!(!is_shown_at(700, cx));
    }

    #[gpui_kit::test]
    fn a_springy_drawer_overshoots_slightly_before_it_settles(cx: &mut TestAppContext) {
        let settings = MotionSettings {
            character: MotionCharacter::Springy,
            ..MotionSettings::default()
        };
        let (opened_at, drawer) = open_drawer(settings, cx);

        let overshoot = measure_peak_slide(&drawer, opened_at, cx) - 1.;
        assert!(overshoot > 0.005 && overshoot < 0.02, "{overshoot}");
        assert_eq!(
            read_slide_at(&drawer, opened_at + Duration::from_millis(300), cx),
            1.
        );
    }
}
