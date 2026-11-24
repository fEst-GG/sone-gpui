use gpui_kit::*;

use super::{Layout, LoggedOut};
use crate::appearance::DerivedTheme;
use crate::auth::{self, Login, SessionStatus, SignedIn};
use crate::pages::CurrentUser;
use crate::playback::Player;

enum Screen {
    Login(Entity<Login>),
    Library(Entity<Layout>),
}

pub struct RootView {
    screen: Screen,
    player: Entity<Player>,
    is_signing_out: bool,
    _login_subscription: Option<Subscription>,
    _logout_subscription: Option<Subscription>,
}

impl RootView {
    pub fn new(is_signed_in: bool, player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let mut root = Self {
            screen: Screen::Login(cx.new(|_| Login::new())),
            player,
            is_signing_out: false,
            _login_subscription: None,
            _logout_subscription: None,
        };
        if is_signed_in {
            root.show_library(cx);
        } else {
            root.show_login(cx);
        }
        root
    }

    fn show_library(&mut self, cx: &mut Context<Self>) {
        let player = self.player.clone();
        let layout = cx.new(|cx| Layout::new(player, cx));
        self._logout_subscription = Some(cx.subscribe(&layout, |this, _, _: &LoggedOut, cx| {
            this.sign_out(cx);
        }));
        self.screen = Screen::Library(layout);
        self._login_subscription = None;
        let session = auth::check_session(cx);
        cx.spawn(async move |this, cx| match session.await {
            SessionStatus::Invalid => {
                this.update(cx, |this, cx| this.show_login(cx)).ok();
            }
            SessionStatus::Active { user_id } => {
                this.update(cx, |this, cx| {
                    if let Screen::Library(layout) = &this.screen {
                        layout.update(cx, |layout, cx| layout.set_user_id(user_id, cx));
                    }
                })
                .ok();
            }
            SessionStatus::Unknown => {}
        })
        .detach();
        cx.notify();
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.is_signing_out {
            return;
        }
        self.is_signing_out = true;
        self.player.update(cx, |player, cx| player.stop(cx));
        let cleared = auth::sign_out(cx);
        cx.spawn(async move |this, cx| {
            let result = cleared.await;
            this.update(cx, |this, cx| {
                this.is_signing_out = false;
                match result {
                    Ok(()) => this.show_login(cx),
                    Err(message) => log::error!("[auth] sign-out did not finish: {message}"),
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_login(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| player.stop(cx));
        cx.set_global(CurrentUser(None));
        crate::pages::reset_caches(cx);
        let login = cx.new(|_| Login::new());
        self._login_subscription = Some(cx.subscribe(&login, |this, _, _: &SignedIn, cx| {
            this.show_library(cx);
        }));
        self._logout_subscription = None;
        self.screen = Screen::Login(login);
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = DerivedTheme::global(cx);
        let root = div()
            .size_full()
            .bg(theme.bg_overlay)
            .text_color(theme.text_primary)
            .line_height(relative(1.5));
        match &self.screen {
            Screen::Login(login) => root.child(login.clone()),
            Screen::Library(layout) => root.child(layout.clone()),
        }
    }
}
