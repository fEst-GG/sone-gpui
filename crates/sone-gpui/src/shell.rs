mod session_retry;

use std::time::Instant;

use gpui_kit::*;
use sone_sync::{CollectionChanged, CollectionKind, SyncTrigger};

use crate::appearance::{DerivedTheme, TypeRole};
use crate::auth::{self, Login, SessionStatus, SignedIn};
use crate::backend::AppState;
use crate::collection::{Library, SessionRejected};
use crate::idle_inhibition::IdleInhibition;
use crate::library::{FavoritesView, PlaylistView};
use crate::menu::MenuHost;
use crate::navigation::{AppView, Sidebar, ViewSelected};
use crate::playback::Player;
use crate::player_bar::PlayerBar;
use crate::reports::PlayReports;
use crate::toast::Toaster;
use session_retry::SessionRetry;

const PAGE_MAX_WIDTH: f32 = 1520.;

pub struct Layout {
    current_view: AppView,
    sidebar: Entity<Sidebar>,
    player_bar: Entity<PlayerBar>,
    playlist_view: Option<Entity<PlaylistView>>,
    favorites_view: Option<Entity<FavoritesView>>,
    is_favorites_pending: bool,
    player: Entity<Player>,
    _sidebar_subscription: Subscription,
    _menu_subscription: Subscription,
    _library_subscription: Subscription,
    _page_subscription: Option<Subscription>,
}

impl Layout {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let current_view = AppView::Home;
        let sidebar = cx.new(|cx| Sidebar::new(current_view.clone(), cx));
        let subscription = cx.subscribe(&sidebar, |this, _, ViewSelected(view), cx| {
            this.navigate(view.clone(), cx);
        });
        let menu_subscription =
            cx.subscribe(&MenuHost::global(cx), |this, _, ViewSelected(view), cx| {
                this.navigate(view.clone(), cx);
            });
        let library_subscription = cx.subscribe(&Library::global(cx), |this, _, change, cx| {
            this.leave_removed_view(change, cx);
        });
        Self {
            current_view,
            sidebar,
            player_bar: cx.new(|cx| PlayerBar::new(player.clone(), cx)),
            playlist_view: None,
            favorites_view: None,
            is_favorites_pending: false,
            player,
            _sidebar_subscription: subscription,
            _menu_subscription: menu_subscription,
            _library_subscription: library_subscription,
            _page_subscription: None,
        }
    }

    fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_user_id(user_id, cx));
    }

    fn leave_removed_view(&mut self, change: &CollectionChanged, cx: &mut Context<Self>) {
        let current_id = match &self.current_view {
            AppView::Playlist { playlist, .. } => &playlist.uuid,
            AppView::PlaylistFolder(folder) => &folder.id,
            _ => return,
        };
        let is_removed = change.kind == CollectionKind::Library
            && change.changes.removed_ids.contains(current_id);
        if is_removed {
            self.navigate(AppView::Home, cx);
        }
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        if view == self.current_view {
            return;
        }
        self._page_subscription = None;
        self.playlist_view = match &view {
            AppView::Playlist {
                playlist,
                is_user_playlist,
            } => {
                let (playlist, is_user_playlist) = (playlist.clone(), *is_user_playlist);
                let player = self.player.clone();
                let playlist_view = cx.new(|cx| {
                    let mut playlist_view =
                        PlaylistView::new(playlist, is_user_playlist, player, cx);
                    playlist_view.load_tracks(cx);
                    playlist_view
                });
                self._page_subscription = Some(cx.subscribe(
                    &playlist_view,
                    |this, _, ViewSelected(view), cx| {
                        this.navigate(view.clone(), cx);
                    },
                ));
                Some(playlist_view)
            }
            _ => None,
        };
        self.favorites_view = None;
        self.is_favorites_pending = view == AppView::Favorites;
        self.current_view = view.clone();
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_current_view(view, cx));
        cx.notify();
    }

    fn show_favorites(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_favorites_pending = false;
        let player = self.player.clone();
        let favorites_view = cx.new(|cx| FavoritesView::new(player, window, cx));
        self._page_subscription = Some(cx.subscribe(
            &favorites_view,
            |this, _, ViewSelected(view), cx| {
                this.navigate(view.clone(), cx);
            },
        ));
        self.favorites_view = Some(favorites_view);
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.is_favorites_pending {
            self.show_favorites(window, cx);
        }
        let content = match (&self.playlist_view, &self.favorites_view) {
            (Some(playlist_view), _) => render_page_area(playlist_view.clone()),
            (_, Some(favorites_view)) => render_page_area(favorites_view.clone()),
            _ => div()
                .id("main-scroll")
                .flex_1()
                .overflow_y_scroll()
                .child(self.render_placeholder(&theme))
                .into_any_element(),
        };
        render_layout(
            &theme,
            self.sidebar.clone(),
            content,
            self.player_bar.clone(),
        )
    }
}

pub fn render_page_area(page: impl IntoElement) -> AnyElement {
    div().flex_1().min_h_0().child(page).into_any_element()
}

pub fn render_layout(
    theme: &DerivedTheme,
    sidebar: impl IntoElement,
    content: AnyElement,
    player_bar: impl IntoElement,
) -> Div {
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
                .child(sidebar)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .bg(theme.bg_base)
                        .child(content),
                ),
        )
        .child(player_bar)
}

enum Screen {
    Login(Entity<Login>),
    Library(Entity<Layout>),
}

pub struct RootView {
    screen: Screen,
    player: Entity<Player>,
    _login_subscription: Option<Subscription>,
    session_retry: SessionRetry,
    _library_subscription: Subscription,
}

impl RootView {
    pub fn new(is_signed_in: bool, player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let library = Library::global(cx);
        let library_subscription = cx.subscribe(&library, |this, _, _: &SessionRejected, cx| {
            if matches!(this.screen, Screen::Library(_)) {
                let is_retry_due = this.session_retry.record_rejection(Instant::now());
                Self::verify_session(cx, is_retry_due);
            }
        });
        if !is_signed_in {
            let (login, subscription) = Self::create_login(cx);
            return Self {
                screen: Screen::Login(login),
                player,
                _login_subscription: Some(subscription),
                session_retry: SessionRetry::default(),
                _library_subscription: library_subscription,
            };
        }
        Self::verify_session(cx, true);
        Self {
            screen: Screen::Library(cx.new(|cx| Layout::new(player.clone(), cx))),
            player,
            _login_subscription: None,
            session_retry: SessionRetry::default(),
            _library_subscription: library_subscription,
        }
    }

    fn verify_session(cx: &mut Context<Self>, is_sync_due: bool) {
        let session = auth::check_session(cx);
        cx.spawn(async move |this, cx| match session.await {
            SessionStatus::Invalid => {
                this.update(cx, |this, cx| this.show_login(cx)).ok();
            }
            SessionStatus::Active { user_id } => {
                this.update(cx, |this, cx| {
                    AppState::global(cx)
                        .collection
                        .record_verified_session(user_id);
                    if let Screen::Library(layout) = &this.screen {
                        layout.update(cx, |layout, cx| layout.set_user_id(user_id, cx));
                    }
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
    }

    fn create_login(cx: &mut Context<Self>) -> (Entity<Login>, Subscription) {
        let login = cx.new(|_| Login::new());
        let subscription = cx.subscribe(&login, |this, _, signed_in: &SignedIn, cx| {
            let player = this.player.clone();
            player.update(cx, |player, cx| player.restore_queue(signed_in.user_id, cx));
            this.screen = Screen::Library(cx.new(|cx| Layout::new(player, cx)));
            this._login_subscription = None;
            this.session_retry = SessionRetry::default();
            PlayReports::restore_session(cx);
            Library::request_sync(SyncTrigger::Startup, cx);
            cx.notify();
        });
        (login, subscription)
    }

    fn show_login(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| player.end_session(cx));
        cx.spawn(async move |_, cx| {
            cx.update(|cx| IdleInhibition::release_all(cx)).await;
        })
        .detach();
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
        let root = match &self.screen {
            Screen::Login(login) => root.child(login.clone()),
            Screen::Library(layout) => root.child(layout.clone()),
        };
        root.relative()
            .child(Toaster::global(cx))
            .child(MenuHost::global(cx))
    }
}
