use std::time::Instant;

use gpui_kit::*;
use sone_sync::SyncTrigger;

use super::pointer_exit::render_pointer_exit_listener;
use super::session_retry::SessionRetry;
use super::{Layout, LoggedOut};
use crate::appearance::DerivedTheme;
use crate::artwork::{clear_images, ArtworkCache};
use crate::auth::{self, Login, SessionStatus, SignedIn};
use crate::backend::AppState;
use crate::collection::{Library, SessionRejected};
use crate::deep_link::DeepLinks;
use crate::header::DisplayName;
use crate::idle_inhibition::IdleInhibition;
use crate::maximized_player::{MaximizedPlayer, MaximizedView};
use crate::menu::MenuHost;
use crate::mini_player::MiniPlayer;
use crate::navigation::FeedUnseen;
use crate::now_playing::Drawer;
use crate::offline_device::OfflineDevice;
use crate::pages::CurrentUser;
use crate::playback::Player;
use crate::proxy_notice::{NetworkSettingsRequested, ProxyNotice};
use crate::reports::PlayReports;
use crate::save_for_later::SavedForLater;
use crate::settings_sheet::{RefreshRequested, SettingsHost, SettingsSheet, SheetClosed, TabId};
use crate::signal_path::SignalPathView;
use crate::toast::Toaster;
use crate::tv::{TvMode, TvShell};
use crate::video::{VideoPlayer, VideoView};
use crate::window_chrome::{render_resize_edges, render_title_bar, TitleBarMode};
use crate::window_layout::AdaptiveLayout;

enum Screen {
    Login(Entity<Login>),
    Library(Entity<Layout>),
}

pub struct RootView {
    window_handle: AnyWindowHandle,
    screen: Screen,
    player: Entity<Player>,
    maximized: Entity<MaximizedView>,
    video: Entity<VideoView>,
    signal_path: Entity<SignalPathView>,
    proxy_notice: Entity<ProxyNotice>,
    settings_sheet: Option<(Entity<SettingsSheet>, Subscription)>,
    tv_shell: Option<Entity<TvShell>>,
    mini_view: Option<AnyView>,
    is_signing_out: bool,
    title_bar_mode: TitleBarMode,
    session_retry: SessionRetry,
    _library_subscription: Subscription,
    _settings_subscription: Subscription,
    _refresh_subscription: Subscription,
    _proxy_notice_subscription: Subscription,
    _deep_link_subscription: Subscription,
    _tv_subscription: Subscription,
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
                    let is_retry_due = this.session_retry.record_rejection(Instant::now());
                    this.verify_session(is_retry_due, cx);
                }
            });
        let settings_subscription = cx.observe(&SettingsHost::global(cx), |this, host, cx| {
            this.sync_settings_sheet(host.read(cx).open_tab(), cx);
        });
        let refresh_subscription = cx.subscribe(
            &SettingsHost::global(cx),
            |this, _, _: &RefreshRequested, cx| {
                if let Screen::Library(layout) = &this.screen {
                    layout.update(cx, |layout, cx| layout.refresh_page(cx));
                }
            },
        );
        let maximized = cx.new(|cx| MaximizedView::new(player.clone(), window, cx));
        let video = cx.new(|cx| VideoView::new(player.clone(), window, cx));
        let signal_path = cx.new(|cx| SignalPathView::new(player.clone(), cx));
        let proxy_notice = cx.new(|cx| ProxyNotice::new(is_signed_in, cx));
        let proxy_notice_subscription =
            cx.subscribe(&proxy_notice, |_, _, _: &NetworkSettingsRequested, cx| {
                SettingsHost::global(cx).update(cx, |host, cx| host.open(TabId::Network, cx));
            });
        let deep_link_subscription = cx.observe(&DeepLinks::global(cx), |this, _, cx| {
            this.open_pending_deep_link(cx)
        });
        let tv_subscription = cx.observe(&TvMode::global(cx), |this, _, cx| this.sync_tv_shell(cx));
        let mut root = Self {
            window_handle: window.window_handle(),
            screen: Screen::Login(cx.new(|_| Login::new())),
            maximized,
            video,
            signal_path,
            proxy_notice,
            settings_sheet: None,
            tv_shell: None,
            mini_view: None,
            player,
            is_signing_out: false,
            title_bar_mode,
            session_retry: SessionRetry::default(),
            _library_subscription: library_subscription,
            _settings_subscription: settings_subscription,
            _refresh_subscription: refresh_subscription,
            _proxy_notice_subscription: proxy_notice_subscription,
            _deep_link_subscription: deep_link_subscription,
            _tv_subscription: tv_subscription,
            _window_subscriptions: Self::observe_window(window, cx),
            _login_subscription: None,
            _logout_subscription: None,
        };
        root.sync_adaptive_layout(window, cx);
        if is_signed_in {
            root.show_library(cx);
        } else {
            root.show_login(cx);
        }
        root
    }

    fn sync_settings_sheet(&mut self, tab: Option<TabId>, cx: &mut Context<Self>) {
        self.settings_sheet = tab.map(|tab| {
            let player = self.player.clone();
            let sheet = cx.new(|cx| SettingsSheet::new(tab, player, cx));
            let subscription = cx.subscribe(&sheet, |_, _, _: &SheetClosed, cx| {
                SettingsHost::global(cx).update(cx, |host, cx| host.close(cx));
            });
            (sheet, subscription)
        });
        cx.notify();
    }

    fn observe_window(window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        vec![
            cx.observe_window_bounds(window, |this, window, cx| {
                this.sync_adaptive_layout(window, cx);
                cx.notify();
            }),
            cx.observe_window_activation(window, |_, window, cx| {
                let trigger = match window.is_window_active() {
                    true => SyncTrigger::WindowActivated,
                    false => SyncTrigger::WindowDeactivated,
                };
                Library::request_sync(trigger, cx);
                cx.notify();
            }),
        ]
    }

    fn sync_adaptive_layout(&self, window: &Window, cx: &mut App) {
        let is_mini_open = MiniPlayer::try_global(cx).is_some_and(|mini| mini.read(cx).is_open());
        if is_mini_open || self.mini_view.is_some() {
            return;
        }
        let viewport = window.viewport_size();
        AdaptiveLayout::global(cx)
            .update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx));
    }

    #[cfg(test)]
    pub fn title_bar_mode(&self) -> TitleBarMode {
        self.title_bar_mode
    }

    pub fn set_title_bar_mode(&mut self, title_bar_mode: TitleBarMode, cx: &mut Context<Self>) {
        self.title_bar_mode = title_bar_mode;
        cx.notify();
    }

    pub fn set_mini_view(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.mini_view = view;
        cx.notify();
    }

    #[cfg(test)]
    pub fn mini_view(&self) -> Option<&AnyView> {
        self.mini_view.as_ref()
    }

    #[cfg(test)]
    pub fn layout(&self) -> Option<&Entity<Layout>> {
        match &self.screen {
            Screen::Library(layout) => Some(layout),
            Screen::Login(_) => None,
        }
    }

    pub fn attach_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_handle = window.window_handle();
        self._window_subscriptions = Self::observe_window(window, cx);
        self.sync_adaptive_layout(window, cx);
        self.maximized
            .update(cx, |maximized, cx| maximized.attach_window(window, cx));
        if let Screen::Library(layout) = &self.screen {
            layout.update(cx, |layout, cx| layout.attach_window(window, cx));
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn window_handle(&self) -> AnyWindowHandle {
        self.window_handle
    }

    fn show_library(&mut self, cx: &mut Context<Self>) {
        let player = self.player.clone();
        let layout = cx.new(|cx| Layout::new(player, cx));
        self._logout_subscription = Some(cx.subscribe(&layout, |this, _, _: &LoggedOut, cx| {
            this.sign_out(cx);
        }));
        self.screen = Screen::Library(layout);
        self.proxy_notice
            .update(cx, |notice, cx| notice.set_offers_settings(true, cx));
        self._login_subscription = None;
        self.open_pending_deep_link(cx);
        self.verify_session(true, cx);
        self.sync_tv_shell(cx);
        cx.notify();
    }

    fn open_pending_deep_link(&mut self, cx: &mut Context<Self>) {
        let Screen::Library(layout) = &self.screen else {
            return;
        };
        let layout = layout.clone();
        let url = DeepLinks::global(cx).update(cx, |deep_links, _| deep_links.take_pending());
        if let Some(url) = url {
            TvMode::global(cx).update(cx, |mode, cx| mode.set_on(false, cx));
            layout.update(cx, |layout, cx| layout.open_deep_link(&url, cx));
        }
    }

    fn verify_session(&mut self, is_sync_due: bool, cx: &mut Context<Self>) {
        let session = auth::check_session(cx);
        cx.spawn(async move |this, cx| match session.await {
            SessionStatus::Invalid => {
                this.update(cx, |this, cx| this.reject_session(cx)).ok();
            }
            SessionStatus::Active { user_id } => {
                this.update(cx, |this, cx| {
                    AppState::global(cx)
                        .collection
                        .record_verified_session(user_id);
                    if let Screen::Library(layout) = &this.screen {
                        layout.update(cx, |layout, cx| layout.set_user_id(user_id, cx));
                    }
                    SavedForLater::global(cx).update(cx, |saved, cx| saved.load_if_missing(cx));
                    if is_sync_due {
                        Library::request_sync(SyncTrigger::Startup, cx);
                    }
                })
                .ok();
            }
            SessionStatus::Unknown => {
                this.update(cx, |this, _| this.session_retry = SessionRetry::default())
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        if self.is_signing_out {
            return;
        }
        self.is_signing_out = true;
        self.player.update(cx, |player, cx| player.sign_out(cx));
        let clear_task = auth::sign_out(cx);
        cx.spawn(async move |this, cx| {
            let result = clear_task.await;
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
        self.player.update(cx, |player, cx| player.end_session(cx));
        let clear_task = auth::clear_library(cx);
        cx.spawn(async move |this, cx| {
            if let Err(message) = clear_task.await {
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

    fn dismiss_menus(&self, cx: &mut Context<Self>) {
        let window_handle = self.window_handle;
        cx.defer(move |cx| {
            window_handle
                .update(cx, |_, window, cx| {
                    MenuHost::global(cx).update(cx, |host, cx| host.dismiss(window, cx));
                })
                .ok();
        });
    }

    fn show_login(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |_, cx| {
            cx.update(IdleInhibition::release_all).await;
        })
        .detach();
        cx.set_global(CurrentUser(None));
        cx.set_global(DisplayName(None));
        crate::pages::reset_caches(cx);
        AppState::global(cx).lyrics.clear_cache();
        clear_images(cx);
        Drawer::global(cx).update(cx, |drawer, cx| drawer.close(cx));
        MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(false, cx));
        VideoPlayer::global(cx).update(cx, |video, cx| video.close(cx));
        SettingsHost::global(cx).update(cx, |host, cx| host.close(cx));
        self.dismiss_menus(cx);
        FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.reset(cx));
        SavedForLater::global(cx).update(cx, |saved, cx| saved.reset(cx));
        let login = cx.new(|_| Login::new());
        self._login_subscription =
            Some(cx.subscribe(&login, |this, _, signed_in: &SignedIn, cx| {
                let user_id = signed_in.user_id;
                this.player
                    .update(cx, |player, cx| player.restore_queue(user_id, cx));
                this.session_retry = SessionRetry::default();
                PlayReports::restore_session(cx);
                this.show_library(cx);
            }));
        self._logout_subscription = None;
        self.screen = Screen::Login(login);
        self.proxy_notice
            .update(cx, |notice, cx| notice.set_offers_settings(false, cx));
        self.sync_tv_shell(cx);
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ArtworkCache::schedule_eviction(cx);
        if let Some(view) = &self.mini_view {
            return view.clone().into_any_element();
        }
        let theme = *DerivedTheme::global(cx);
        let content = match &self.screen {
            Screen::Login(login) => login.clone().into_any_element(),
            Screen::Library(layout) => match &self.tv_shell {
                Some(tv_shell) => tv_shell.clone().into_any_element(),
                None => layout.clone().into_any_element(),
            },
        };
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_overlay)
            .text_color(theme.text_primary)
            .line_height(relative(1.5));
        if self.title_bar_mode.has_title_bar() {
            root = root.child(render_title_bar(window, &theme));
        }
        root = root.child(self.proxy_notice.clone());
        root = root.child(div().flex_1().min_h_0().overflow_hidden().child(content));
        if self.title_bar_mode.has_resize_edges() {
            root = root.children(render_resize_edges(window));
        }
        root.child(self.maximized.clone())
            .child(self.video.clone())
            .child(self.signal_path.clone())
            .children(self.settings_sheet.as_ref().map(|(sheet, _)| sheet.clone()))
            .child(render_pointer_exit_listener())
            .child(Toaster::global(cx))
            .child(MenuHost::global(cx))
            .children(OfflineDevice::try_global(cx))
            .into_any_element()
    }
}

mod tv_mode;

#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod settings_tests;

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{point, px, size, AppContext, TestAppContext};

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
    use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget, PlaylistDraft};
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

    #[gpui_kit::test]
    fn a_rejected_session_closes_the_dialog_that_was_open(cx: &mut TestAppContext) {
        connect_library(cx, |_| {});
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
        cx.update(|window, cx| {
            let draft = PlaylistDraft::New {
                track_ids: Vec::new(),
                folder_id: None,
            };
            MenuHost::open_playlist_dialog(draft, window, cx);
        });
        assert!(cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));

        root.update(cx, |root, cx| root.reject_session(cx));
        wait_until(cx, |cx| {
            root.read_with(cx, |root, _| matches!(root.screen, Screen::Login(_)))
        });

        assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
    }

    #[gpui_kit::test]
    fn escape_leaves_fullscreen_once_no_menu_or_dialog_is_open(cx: &mut TestAppContext) {
        connect_library(cx, |_| {});
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
            cx.set_global(ArtworkCache::default());
        });
        let (_, events) = tokio::sync::mpsc::unbounded_channel();
        let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
        let (_, cx) = cx.add_window_view(|window, cx| {
            RootView::new(true, TitleBarMode::Native, player, window, cx)
        });
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, _| window.toggle_fullscreen());
        cx.simulate_keystrokes("ctrl-k escape");
        assert!(cx.update(|window, _| window.is_fullscreen()));
        cx.update(|window, cx| {
            let target = MenuTarget::Media(MediaTarget::Artist {
                artist_id: 9,
                name: "Daft Punk".into(),
            });
            MenuHost::open(
                target,
                MenuAnchor::Cursor(point(px(300.), px(300.))),
                window,
                cx,
            );
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes("escape");
        assert!(cx.update(|window, _| window.is_fullscreen()));
        assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
        cx.update(|window, cx| {
            let draft = PlaylistDraft::New {
                track_ids: Vec::new(),
                folder_id: None,
            };
            MenuHost::open_playlist_dialog(draft, window, cx);
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.simulate_keystrokes("escape");
        assert!(cx.update(|window, _| window.is_fullscreen()));
        assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));

        cx.simulate_keystrokes("escape");
        assert!(!cx.update(|window, _| window.is_fullscreen()));
    }
}
