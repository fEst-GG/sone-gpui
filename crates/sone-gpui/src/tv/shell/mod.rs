mod input;
mod mini_bar;
mod rail;
mod screens;
#[cfg(test)]
mod tests;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::focus::FocusRing;
use super::home::TvHome;
use super::now_playing::TvNowPlaying;
use super::prompt::{PromptClosed, TvPrompt};
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::menu::{DialogRequest, MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;
use crate::shortcuts;
use crate::video::VideoPlayer;

const RAIL_WIDTH_PX: f32 = 240.;

fn is_same_root(root: &AppView, view: &AppView) -> bool {
    std::mem::discriminant(root) == std::mem::discriminant(view)
}

struct OpenPrompt {
    prompt: Entity<TvPrompt>,
    saved_focus: Option<SharedString>,
    _subscription: Subscription,
}

struct StackEntry {
    view: AppView,
    screen: AnyView,
    saved_focus: Option<SharedString>,
    _subscription: Subscription,
}

pub struct TvShell {
    player: Entity<Player>,
    ring: FocusRing,
    focus_handle: FocusHandle,
    home: Entity<TvHome>,
    stack: Vec<StackEntry>,
    now_playing: Entity<TvNowPlaying>,
    is_now_playing_open: bool,
    now_playing_saved_focus: Option<SharedString>,
    needs_focus: bool,
    is_video_open: bool,
    prompt: Option<OpenPrompt>,
    _subscriptions: Vec<Subscription>,
}

impl TvShell {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let ring = FocusRing::default();
        let home = cx.new(|cx| TvHome::new(player.clone(), ring.clone(), cx));
        let now_playing = cx.new(|cx| TvNowPlaying::new(player.clone(), ring.clone(), cx));
        let mut subscriptions = vec![
            cx.subscribe(&home, |this, _, request, cx| {
                this.handle_request(request, cx)
            }),
            cx.subscribe(&now_playing, |this, _, request, cx| {
                this.handle_request(request, cx)
            }),
            cx.subscribe(
                &MenuHost::global(cx),
                |this, _, request: &DialogRequest, cx| this.open_prompt(request, cx),
            ),
            cx.subscribe(&MenuHost::global(cx), |this, _, ViewSelected(view), cx| {
                this.open(view.clone(), cx)
            }),
            cx.observe(&player, |_, _, cx| cx.notify()),
        ];
        let video = VideoPlayer::try_global(cx);
        let is_video_open = video.as_ref().is_some_and(|video| video.read(cx).is_open());
        if let Some(video) = video {
            subscriptions.push(cx.observe(&video, Self::maximize_new_video));
        }
        Self {
            player,
            ring,
            focus_handle: cx.focus_handle(),
            home,
            stack: Vec::new(),
            now_playing,
            is_now_playing_open: false,
            now_playing_saved_focus: None,
            needs_focus: true,
            is_video_open,
            prompt: None,
            _subscriptions: subscriptions,
        }
    }

    fn open_track_menu(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(track), Some(bounds)) = (
            self.player.read(cx).current_track().cloned(),
            self.ring.current_bounds(),
        ) else {
            return;
        };
        let target = MenuTarget::Track(Box::new(TrackTarget {
            track,
            playlist: None,
        }));
        MenuHost::open(target, MenuAnchor::Button(bounds), window, cx);
    }

    fn maximize_new_video(&mut self, video: Entity<VideoPlayer>, cx: &mut Context<Self>) {
        let is_open = video.read(cx).is_open();
        if is_open && !self.is_video_open {
            video.update(cx, |video, cx| video.set_maximized(true, cx));
        }
        self.is_video_open = is_open;
    }

    fn handle_request(&mut self, request: &TvRequest, cx: &mut Context<Self>) {
        match request {
            TvRequest::Open(view) => self.open(view.clone(), cx),
            TvRequest::ShowNowPlaying => self.show_now_playing(cx),
            TvRequest::ShowHome => self.show_home(cx),
        }
    }

    fn open(&mut self, view: AppView, cx: &mut Context<Self>) {
        let saved_focus = match self.is_now_playing_open {
            true => self.now_playing_saved_focus.take(),
            false => self.ring.content_focus(),
        };
        self.is_now_playing_open = false;
        let (screen, subscription) = self.build_screen(view.clone(), cx);
        self.stack.push(StackEntry {
            view,
            screen,
            saved_focus,
            _subscription: subscription,
        });
        self.ring.focus(None);
        cx.notify();
    }

    fn show_now_playing(&mut self, cx: &mut Context<Self>) {
        if !self.is_now_playing_open {
            self.is_now_playing_open = true;
            self.now_playing_saved_focus = self.ring.content_focus();
        }
        self.ring.focus(None);
        cx.notify();
    }

    fn show_home(&mut self, cx: &mut Context<Self>) {
        let focus = match (self.is_now_playing_open, self.stack.first()) {
            (_, Some(bottom)) => bottom.saved_focus.clone(),
            (true, None) => self.now_playing_saved_focus.clone(),
            (false, None) => self.ring.content_focus(),
        };
        self.stack.clear();
        self.is_now_playing_open = false;
        self.now_playing_saved_focus = None;
        self.ring.focus(focus);
        cx.notify();
    }

    fn show_root(&mut self, view: AppView, cx: &mut Context<Self>) {
        if self
            .current_root()
            .is_some_and(|root| is_same_root(root, &view))
        {
            let focus = match self.stack.get(1) {
                Some(above) => above.saved_focus.clone(),
                None if self.is_now_playing_open => self.now_playing_saved_focus.clone(),
                None => self.ring.content_focus(),
            };
            self.stack.truncate(1);
            self.is_now_playing_open = false;
            self.now_playing_saved_focus = None;
            self.ring.focus(focus);
            cx.notify();
            return;
        }
        self.show_home(cx);
        self.open(view, cx);
    }

    fn current_root(&self) -> Option<&AppView> {
        self.stack.first().map(|entry| &entry.view)
    }

    fn open_prompt(&mut self, request: &DialogRequest, cx: &mut Context<Self>) {
        if self.prompt.is_some() {
            return;
        }
        let prompt = cx.new(|_| TvPrompt::new(request, self.ring.clone()));
        let subscription = cx.subscribe(&prompt, |this, _, _: &PromptClosed, cx| {
            this.close_prompt(cx)
        });
        self.prompt = Some(OpenPrompt {
            prompt,
            saved_focus: self.ring.current(),
            _subscription: subscription,
        });
        self.ring.focus(None);
        cx.notify();
    }

    fn close_prompt(&mut self, cx: &mut Context<Self>) {
        let is_busy = self
            .prompt
            .as_ref()
            .is_some_and(|open| open.prompt.read(cx).is_busy());
        if is_busy {
            return;
        }
        if let Some(open) = self.prompt.take() {
            self.ring.focus(open.saved_focus);
            cx.notify();
        }
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(video) = shortcuts::find_topmost_video(cx) {
            video.update(cx, |video, cx| video.close(cx));
            return;
        }
        if shortcuts::dismiss_overlay(window, cx) {
            return;
        }
        if self.prompt.is_some() {
            self.close_prompt(cx);
            return;
        }
        if self.is_now_playing_open {
            self.is_now_playing_open = false;
            self.ring.focus(self.now_playing_saved_focus.take());
        } else if let Some(entry) = self.stack.pop() {
            self.ring.focus(entry.saved_focus);
        } else {
            self.ring.focus_side_entry();
        }
        cx.notify();
    }

    fn render_screen(&self) -> AnyView {
        if self.is_now_playing_open {
            return self.now_playing.clone().into();
        }
        match self.stack.last() {
            Some(entry) => entry.screen.clone(),
            None => self.home.clone().into(),
        }
    }
}

impl Render for TvShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.needs_focus || window.focused(cx).is_none() {
            self.needs_focus = false;
            window.focus(&self.focus_handle, cx);
        }
        let theme = *DerivedTheme::global(cx);
        div()
            .id("tv-shell")
            .debug_selector(|| "tv-shell".into())
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key))
            .relative()
            .size_full()
            .bg(theme.bg_base)
            .text_color(theme.text_primary)
            .child(self.ring.render_frame_start())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .left(px(RAIL_WIDTH_PX))
                    .flex()
                    .flex_col()
                    .child(div().flex_1().min_h_0().child(match &self.prompt {
                        Some(open) => open.prompt.clone().into(),
                        None => self.render_screen(),
                    }))
                    .children(
                        self.render_mini_bar(&theme, cx)
                            .filter(|_| self.prompt.is_none()),
                    ),
            )
            .when(self.prompt.is_none(), |this| {
                this.child(self.render_rail(&theme, cx))
            })
            .child(self.ring.render_frame_end())
    }
}
