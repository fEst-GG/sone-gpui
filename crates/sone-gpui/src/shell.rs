use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::auth::{self, Login, SessionStatus, SignedIn};
use crate::navigation::{AppView, Sidebar, ViewSelected};
use crate::player::PlayerBar;

const PAGE_MAX_WIDTH: f32 = 1520.;

pub struct Layout {
    current_view: AppView,
    sidebar: Entity<Sidebar>,
    player_bar: Entity<PlayerBar>,
    _sidebar_subscription: Subscription,
}

impl Layout {
    pub fn new(volume: f32, cx: &mut Context<Self>) -> Self {
        let current_view = AppView::Home;
        let sidebar = cx.new(|cx| Sidebar::new(current_view.clone(), cx));
        let subscription = cx.subscribe(&sidebar, |this, _, ViewSelected(view), cx| {
            this.navigate(view.clone(), cx);
        });
        Self {
            current_view,
            sidebar,
            player_bar: cx.new(|cx| PlayerBar::new(volume, cx)),
            _sidebar_subscription: subscription,
        }
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        if view == self.current_view {
            return;
        }
        self.current_view = view.clone();
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_current_view(view, cx));
        cx.notify();
    }

    fn render_placeholder(&self, theme: &DerivedTheme) -> impl IntoElement {
        div()
            .mx_auto()
            .w_full()
            .max_w(px(PAGE_MAX_WIDTH))
            .px_6()
            .pt_6()
            .child(
                div()
                    .text_size(px(30.))
                    .line_height(px(36.))
                    .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child(self.current_view.title()),
            )
    }
}

impl Render for Layout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_overlay)
            .text_color(theme.text_primary)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.sidebar.clone())
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .bg(theme.bg_base)
                            .child(
                                div()
                                    .id("main-scroll")
                                    .flex_1()
                                    .overflow_y_scroll()
                                    .child(self.render_placeholder(&theme)),
                            ),
                    ),
            )
            .child(self.player_bar.clone())
    }
}

enum Screen {
    Login(Entity<Login>),
    Library(Entity<Layout>),
}

pub struct RootView {
    screen: Screen,
    volume: f32,
    _login_subscription: Option<Subscription>,
}

impl RootView {
    pub fn new(is_signed_in: bool, volume: f32, cx: &mut Context<Self>) -> Self {
        if !is_signed_in {
            let (login, subscription) = Self::create_login(cx);
            return Self {
                screen: Screen::Login(login),
                volume,
                _login_subscription: Some(subscription),
            };
        }
        let session = auth::check_session(cx);
        cx.spawn(async move |this, cx| {
            if session.await == SessionStatus::Invalid {
                this.update(cx, |this, cx| this.show_login(cx)).ok();
            }
        })
        .detach();
        Self {
            screen: Screen::Library(cx.new(|cx| Layout::new(volume, cx))),
            volume,
            _login_subscription: None,
        }
    }

    fn create_login(cx: &mut Context<Self>) -> (Entity<Login>, Subscription) {
        let login = cx.new(|_| Login::new());
        let subscription = cx.subscribe(&login, |this, _, _: &SignedIn, cx| {
            let volume = this.volume;
            this.screen = Screen::Library(cx.new(|cx| Layout::new(volume, cx)));
            this._login_subscription = None;
            cx.notify();
        });
        (login, subscription)
    }

    fn show_login(&mut self, cx: &mut Context<Self>) {
        let (login, subscription) = Self::create_login(cx);
        self.screen = Screen::Login(login);
        self._login_subscription = Some(subscription);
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
