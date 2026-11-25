use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{has_overflow, render_scrollbar, DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::collection::Library;
use crate::header::{render_header, EntryOpened, LogOutRequested, MenuEntry, SearchBar, UserMenu};
use crate::library::{FavoritesView, PlaylistView};
use crate::maximized_player::MaximizedPlayer;
use crate::menu::MenuHost;
use crate::navigation::{AppView, NavigationHistory, Sidebar, ViewSelected};
use crate::now_playing::{Drawer, DrawerView};
use crate::pages::{CurrentUser, Page, PageScroll};
use crate::playback::Player;
use crate::player_bar::PlayerBar;
use crate::settings_sheet::{SettingsSheet, SheetClosed, TabId};
use crate::signal_path::SignalPathPanel;
use crate::smooth_scroll::SmoothScroll;

const PAGE_MAX_WIDTH: f32 = 1520.;
const SCROLL_RESTORE_TIMEOUT: Duration = Duration::from_secs(15);

mod menu_overlay;
mod navigation;
pub(crate) mod pointer_exit;
mod root;
mod session_retry;

pub use root::RootView;

pub struct LoggedOut;

pub struct Layout {
    history: NavigationHistory,
    sidebar: Entity<Sidebar>,
    player_bar: Entity<PlayerBar>,
    drawer_view: Entity<DrawerView>,
    playlist_view: Option<Entity<PlaylistView>>,
    favorites_view: Option<Entity<FavoritesView>>,
    is_favorites_pending: bool,
    page: Option<Page>,
    scroll: PageScroll,
    smooth_scroll: SmoothScroll,
    pending_restore: Option<(f32, Instant)>,
    has_scrollbar_gutter: bool,
    search_bar: Option<Entity<SearchBar>>,
    user_menu: Entity<UserMenu>,
    open_entry: Option<MenuEntry>,
    settings_sheet: Option<(Entity<SettingsSheet>, Subscription)>,
    player: Entity<Player>,
    focus_handle: FocusHandle,
    _sidebar_subscription: Subscription,
    _header_subscriptions: Vec<Subscription>,
    _page_subscription: Option<Subscription>,
    _menu_subscription: Subscription,
    _drawer_subscription: Subscription,
    _library_subscription: Subscription,
}

impl EventEmitter<LoggedOut> for Layout {}

impl Layout {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        Self::build(player, true, cx)
    }

    #[cfg(test)]
    pub fn without_network(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        Self::build(player, false, cx)
    }

    fn build(player: Entity<Player>, is_networked: bool, cx: &mut Context<Self>) -> Self {
        let current_view = if is_networked {
            AppView::Home
        } else {
            AppView::NotFound
        };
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
        let drawer_view = cx.new(|cx| DrawerView::new(player.clone(), cx));
        let drawer_subscription = cx.subscribe(&drawer_view, |this, _, ViewSelected(view), cx| {
            this.navigate(view.clone(), cx);
        });
        let user_menu = cx.new(|_| UserMenu::new());
        let header_subscriptions = vec![
            cx.subscribe(&user_menu, |this, _, ViewSelected(view), cx| {
                this.navigate(view.clone(), cx);
            }),
            cx.subscribe(&user_menu, |this, _, EntryOpened(entry), cx| {
                this.open_entry_view(*entry, cx);
            }),
            cx.subscribe(&user_menu, |_, _, _: &LogOutRequested, cx| {
                cx.emit(LoggedOut);
            }),
        ];
        let scroll = PageScroll(ScrollHandle::new());
        let mut layout = Self {
            history: NavigationHistory::new(current_view.clone()),
            sidebar,
            player_bar: cx.new(|cx| PlayerBar::new(player.clone(), cx)),
            drawer_view,
            playlist_view: None,
            favorites_view: None,
            is_favorites_pending: false,
            page: None,
            smooth_scroll: SmoothScroll::new(&scroll.0),
            scroll,
            pending_restore: None,
            has_scrollbar_gutter: false,
            search_bar: None,
            user_menu,
            open_entry: None,
            settings_sheet: None,
            player,
            focus_handle: cx.focus_handle(),
            _sidebar_subscription: subscription,
            _header_subscriptions: header_subscriptions,
            _page_subscription: None,
            _menu_subscription: menu_subscription,
            _drawer_subscription: drawer_subscription,
            _library_subscription: library_subscription,
        };
        layout.show_current(cx);
        layout
    }

    fn open_entry_view(&mut self, entry: MenuEntry, cx: &mut Context<Self>) {
        match entry {
            MenuEntry::Settings => self.open_settings(TabId::Playback, cx),
            _ => self.open_entry = Some(entry),
        }
        cx.notify();
    }

    fn open_settings(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let player = self.player.clone();
        let sheet = cx.new(|cx| SettingsSheet::new(tab, player, cx));
        let subscription = cx.subscribe(&sheet, |this, _, _: &SheetClosed, cx| {
            this.settings_sheet = None;
            cx.notify();
        });
        self.settings_sheet = Some((sheet, subscription));
    }

    fn set_user_id(&mut self, user_id: u64, cx: &mut Context<Self>) {
        cx.set_global(CurrentUser(Some(user_id)));
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_user_id(user_id, cx));
        self.user_menu
            .update(cx, |menu, cx| menu.load_user(user_id, cx));
    }

    pub fn attach_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.search_bar = None;
        if let Some(favorites_view) = &self.favorites_view {
            favorites_view.update(cx, |view, cx| view.attach_window(window, cx));
        }
        cx.notify();
    }

    fn ensure_search_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SearchBar> {
        if let Some(search_bar) = &self.search_bar {
            return search_bar.clone();
        }
        let player = self.player.clone();
        let search_bar = cx.new(|cx| SearchBar::new(player, window, cx));
        self._header_subscriptions.push(cx.subscribe(
            &search_bar,
            |this, _, ViewSelected(view), cx| {
                this.navigate(view.clone(), cx);
            },
        ));
        if let AppView::Search { query, .. } = self.history.current() {
            let query = query.clone();
            search_bar.update(cx, |search_bar, cx| search_bar.set_query(&query, cx));
        }
        self.search_bar = Some(search_bar.clone());
        search_bar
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
                    .child(self.history.current().title()),
            )
    }
}

impl Render for Layout {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.is_favorites_pending {
            self.show_favorites(window, cx);
        }
        let search_bar = self.ensure_search_bar(window, cx);
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }
        let search_shortcut = search_bar.clone();
        self.restore_scroll(window);
        let has_overflow = has_overflow(&self.scroll.0);
        if has_overflow != self.has_scrollbar_gutter {
            self.has_scrollbar_gutter = has_overflow;
            cx.notify();
        }
        let title: SharedString = match self.history.current() {
            view @ AppView::Search { .. } => view.title(),
            _ => SharedString::default(),
        };
        let header = render_header(
            title,
            search_bar,
            self.user_menu.clone(),
            Box::new(cx.listener(|this, _, _, cx| this.go_back(cx))),
            Box::new(cx.listener(|this, _, _, cx| this.go_forward(cx))),
            &theme,
        );
        let page_content = match (&self.playlist_view, &self.favorites_view, &self.page) {
            (Some(playlist_view), _, _) => render_page_area(playlist_view.clone()),
            (_, Some(favorites_view), _) => render_page_area(favorites_view.clone()),
            (None, None, page) => div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("main-scroll")
                        .size_full()
                        .when(self.has_scrollbar_gutter, |this| {
                            this.pr(px(SCROLLBAR_WIDTH))
                        })
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll.0)
                        .on_scroll(cx.listener(|this, _, _, _| this.pending_restore = None))
                        .child(match page {
                            Some(page) => page.view.clone().into_any_element(),
                            None => self.render_placeholder(&theme).into_any_element(),
                        }),
                )
                .child(self.smooth_scroll.render_listener())
                .child(render_scrollbar(&self.scroll.0, &theme))
                .into_any_element(),
        };
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(page_content)
            .into_any_element();
        let mut layout = render_layout(
            &theme,
            self.sidebar.clone(),
            content,
            self.player_bar.clone(),
        )
        .relative()
        .track_focus(&self.focus_handle)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let modifiers = event.keystroke.modifiers;
            match event.keystroke.key.as_str() {
                "k" if modifiers.control => {
                    search_shortcut.update(cx, |search_bar, cx| search_bar.focus_input(window, cx));
                }
                "escape" if cx.has_active_drag() => {
                    cx.stop_active_drag(window);
                }
                "escape" if this.settings_sheet.is_some() => {
                    this.settings_sheet = None;
                    cx.notify();
                }
                "escape" if is_signal_path_open(cx) && !MenuHost::global(cx).read(cx).is_open() => {
                    SignalPathPanel::global(cx).update(cx, |panel, cx| panel.close(cx));
                }
                "escape" if is_maximized_open(cx) && !MenuHost::global(cx).read(cx).is_open() => {
                    MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(false, cx));
                }
                "escape" if is_drawer_open(cx) && !MenuHost::global(cx).read(cx).is_open() => {
                    Drawer::global(cx).update(cx, |drawer, cx| drawer.close(cx));
                }
                "escape" if window.is_fullscreen() && !MenuHost::global(cx).read(cx).is_open() => {
                    window.toggle_fullscreen()
                }
                "left" if modifiers.alt => this.go_back(cx),
                "right" if modifiers.alt => this.go_forward(cx),
                _ => {}
            }
        }))
        .on_mouse_up(
            MouseButton::Navigate(NavigationDirection::Back),
            cx.listener(|this, _, _, cx| this.go_back(cx)),
        )
        .on_mouse_up(
            MouseButton::Navigate(NavigationDirection::Forward),
            cx.listener(|this, _, _, cx| this.go_forward(cx)),
        );
        layout = layout.child(self.drawer_view.clone());
        if let Some(entry) = self.open_entry {
            layout = layout.child(self.render_overlay(entry, &theme, cx));
        }
        if let Some((sheet, _)) = &self.settings_sheet {
            layout = layout.child(sheet.clone());
        }
        layout
    }
}

#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod tests;

fn is_signal_path_open(cx: &App) -> bool {
    SignalPathPanel::global(cx).read(cx).is_open()
}

fn is_maximized_open(cx: &App) -> bool {
    MaximizedPlayer::global(cx).read(cx).is_open()
}

fn is_drawer_open(cx: &App) -> bool {
    Drawer::global(cx).read(cx).is_open()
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
