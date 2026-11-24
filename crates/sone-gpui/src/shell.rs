use gpui_kit::*;
use tidal_client::settings::Settings;

use crate::appearance::DerivedTheme;
use crate::auth::{self, Login, SessionStatus, SignedIn};

enum Screen {
    Login(Entity<Login>),
    Library,
}

pub struct RootView {
    screen: Screen,
    _login_subscription: Option<Subscription>,
}

impl RootView {
    pub fn new(settings: Settings, cx: &mut Context<Self>) -> Self {
        let mut root = Self {
            screen: Screen::Library,
            _login_subscription: None,
        };
        if settings.auth_tokens.is_none() {
            root.show_login(cx);
            return root;
        }
        let session = auth::restore_session(settings, cx);
        cx.spawn(async move |this, cx| {
            if session.await == SessionStatus::Invalid {
                this.update(cx, |this, cx| this.show_login(cx)).ok();
            }
        })
        .detach();
        root
    }

    fn show_login(&mut self, cx: &mut Context<Self>) {
        let login = cx.new(|_| Login::new());
        self._login_subscription = Some(cx.subscribe(&login, |this, _, _: &SignedIn, cx| {
            this.screen = Screen::Library;
            this._login_subscription = None;
            cx.notify();
        }));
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
            .text_color(theme.text_primary);
        match &self.screen {
            Screen::Login(login) => root.child(login.clone()),
            Screen::Library => root,
        }
    }
}
