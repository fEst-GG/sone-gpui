use gpui_kit::*;

use super::{Layout, LoggedOut};
use crate::appearance::DerivedTheme;
use crate::auth::{self, Login, SessionStatus, SignedIn};
use crate::pages::CurrentUser;
use crate::playback::Player;
use crate::window_chrome::{render_resize_edges, render_title_bar, TitleBarMode};

enum Screen {
    Login(Entity<Login>),
    Library(Entity<Layout>),
}

pub struct RootView {
    screen: Screen,
    player: Entity<Player>,
    is_signing_out: bool,
    title_bar_mode: TitleBarMode,
    _window_subscriptions: Vec<Subscription>,
    _login_subscription: Option<Subscription>,
    _logout_subscription: Option<Subscription>,
}

impl RootView {
    pub fn new(
        is_signed_in: bool,
        title_bar_mode: TitleBarMode,
        player: Entity<Player>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut root = Self {
            screen: Screen::Login(cx.new(|_| Login::new())),
            player,
            is_signing_out: false,
            title_bar_mode,
            _window_subscriptions: vec![
                cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
                cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            ],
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
        self.player.update(cx, |player, cx| player.clear(cx));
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
        self.player.update(cx, |player, cx| player.clear(cx));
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = DerivedTheme::global(cx);
        let content = match &self.screen {
            Screen::Login(login) => login.clone().into_any_element(),
            Screen::Library(layout) => layout.clone().into_any_element(),
        };
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_overlay)
            .text_color(theme.text_primary)
            .line_height(relative(1.5));
        if self.title_bar_mode.shows_title_bar() {
            root = root.child(render_title_bar(window, theme));
        }
        root = root.child(div().flex_1().min_h_0().overflow_hidden().child(content));
        if self.title_bar_mode.shows_resize_edges() {
            root = root.children(render_resize_edges(window));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{px, size, AppContext, TestAppContext};

    use super::RootView;
    use crate::appearance::{apply_theme, DEFAULT_THEME};
    use crate::artwork::ArtworkCache;
    use crate::backend::AppState;
    use crate::playback::Player;
    use crate::window_chrome::TitleBarMode;

    fn has_title_bar(cx: &mut TestAppContext, mode: TitleBarMode) -> bool {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
            cx.set_global(AppState::for_tests());
            cx.set_global(ArtworkCache::default());
        });
        let (_, events) = tokio::sync::mpsc::unbounded_channel();
        let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let root = cx.new(|cx| RootView::new(false, mode, player, window, cx));
            Root::new(root, window, cx)
        });
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("title-bar").is_some()
    }

    #[gpui_kit::test]
    fn only_the_custom_mode_shows_the_title_bar(cx: &mut TestAppContext) {
        assert!(has_title_bar(cx, TitleBarMode::Custom));
        assert!(!has_title_bar(cx, TitleBarMode::Native));
        assert!(!has_title_bar(cx, TitleBarMode::Hidden));
    }
}
