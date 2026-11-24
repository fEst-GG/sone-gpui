use std::time::{Duration, Instant};

use gpui_kit::*;
use sone_sync::SyncTrigger;

use super::{Layout, LoggedOut};
use crate::appearance::DerivedTheme;
use crate::auth::{self, Login, SessionStatus, SignedIn};
use crate::collection::{Library, SessionRejected};
use crate::menu::MenuHost;
use crate::navigation::FeedUnseen;
use crate::pages::CurrentUser;
use crate::playback::Player;
use crate::toast::Toaster;
use crate::window_chrome::{render_resize_edges, render_title_bar, TitleBarMode};

const REJECTION_COOLDOWN: Duration = Duration::from_secs(5 * 60);

enum Screen {
    Login(Entity<Login>),
    Library(Entity<Layout>),
}

pub struct RootView {
    screen: Screen,
    player: Entity<Player>,
    is_signing_out: bool,
    title_bar_mode: TitleBarMode,
    rejected_at: Option<Instant>,
    _library_subscription: Subscription,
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
        let library_subscription =
            cx.subscribe(&Library::global(cx), |this, _, _: &SessionRejected, cx| {
                if matches!(this.screen, Screen::Library(_)) {
                    let is_retry_due = this
                        .rejected_at
                        .replace(Instant::now())
                        .is_none_or(|rejected_at| rejected_at.elapsed() > REJECTION_COOLDOWN);
                    this.verify_session(is_retry_due, cx);
                }
            });
        let mut root = Self {
            screen: Screen::Login(cx.new(|_| Login::new())),
            player,
            is_signing_out: false,
            title_bar_mode,
            rejected_at: None,
            _library_subscription: library_subscription,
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
        self.verify_session(true, cx);
        cx.notify();
    }

    fn verify_session(&mut self, is_sync_due: bool, cx: &mut Context<Self>) {
        let session = auth::check_session(cx);
        cx.spawn(async move |this, cx| match session.await {
            SessionStatus::Invalid => {
                this.update(cx, |this, cx| this.reject_session(cx)).ok();
            }
            SessionStatus::Active { user_id } => {
                this.update(cx, |this, cx| {
                    if let Screen::Library(layout) = &this.screen {
                        layout.update(cx, |layout, cx| layout.set_user_id(user_id, cx));
                    }
                    if is_sync_due {
                        Library::request_sync(SyncTrigger::Startup, cx);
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

    fn reject_session(&mut self, cx: &mut Context<Self>) {
        if self.is_signing_out {
            return;
        }
        self.is_signing_out = true;
        let cleared = auth::clear_library(cx);
        cx.spawn(async move |this, cx| {
            if let Err(message) = cleared.await {
                log::error!("[auth] the library was not cleared: {message}");
            }
            this.update(cx, |this, cx| {
                this.is_signing_out = false;
                this.show_login(cx);
            })
            .ok();
        })
        .detach();
    }

    fn show_login(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| player.clear(cx));
        cx.set_global(CurrentUser(None));
        crate::pages::reset_caches(cx);
        FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.reset(cx));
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
        let theme = *DerivedTheme::global(cx);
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
            root = root.child(render_title_bar(window, &theme));
        }
        root = root.child(div().flex_1().min_h_0().overflow_hidden().child(content));
        if self.title_bar_mode.shows_resize_edges() {
            root = root.children(render_resize_edges(window));
        }
        root.child(Toaster::global(cx)).child(MenuHost::global(cx))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{px, size, AppContext, TestAppContext};

    use fake_tidal::Fault;
    use serde_json::json;
    use sone_store::Favorite;
    use tidal_client::tidal_api::FavoriteKind;

    use super::{RootView, Screen};
    use crate::appearance::{apply_theme, DEFAULT_THEME};
    use crate::artwork::ArtworkCache;
    use crate::backend::AppState;
    use crate::collection::test_support::open_library;
    use crate::collection::test_support::{connect_library, wait_until};
    use crate::playback::Player;
    use crate::window_chrome::TitleBarMode;

    fn has_title_bar(cx: &mut TestAppContext, mode: TitleBarMode) -> bool {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
            cx.set_global(ArtworkCache::default());
        });
        open_library(cx, |_| {});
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

    #[gpui_kit::test]
    fn a_rejected_session_empties_the_library_before_the_login(cx: &mut TestAppContext) {
        let server = connect_library(cx, |store| {
            store
                .upsert_favorites(
                    FavoriteKind::Track,
                    &[Favorite {
                        id: "7".into(),
                        added_at: "2026".into(),
                        item: json!({}),
                    }],
                )
                .unwrap();
        });
        server.state().like("tracks", 7);
        server.fail_next("GET", "sessions", Fault::Status(403, "{}".into()));
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
            cx.set_global(ArtworkCache::default());
        });
        let (_, events) = tokio::sync::mpsc::unbounded_channel();
        let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
        let (root, cx) = cx.add_window_view(|window, cx| {
            RootView::new(true, TitleBarMode::Native, player, window, cx)
        });

        wait_until(cx, |cx| {
            root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
        });

        let store_rows = cx.update(|_, cx| {
            let store = AppState::global(cx).collection.store();
            store.favorites(FavoriteKind::Track).unwrap()
        });
        assert!(store_rows.is_empty());
    }
}
