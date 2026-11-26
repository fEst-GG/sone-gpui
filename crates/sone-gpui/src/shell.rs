use gpui_kit::*;

use crate::about_modal::AboutModal;
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::header::{render_header, EntryOpened, LogOutRequested, MenuEntry, SearchBar, UserMenu};
use crate::library::{FavoritesView, PlaylistView};
use crate::menu::MenuHost;
use crate::navigation::{render_sidebar, AppView, NavigationHistory, Sidebar, ViewSelected};
use crate::now_playing::{DrawerView, PLAYER_BAR_HEIGHT};
use crate::pages::{CurrentUser, Page};
use crate::playback::Player;
use crate::player_bar::PlayerBar;
use crate::redraw::render_cached;
use crate::settings_sheet::{SettingsHost, TabId};
use crate::shortcuts::{self, ActionId};
use crate::shortcuts_modal::ShortcutsModal;

mod deep_link;
mod navigation;
mod page_area;
pub(crate) mod pointer_exit;
mod root;
mod session_retry;

use page_area::PageArea;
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
    page_area: Entity<PageArea>,
    search_bar: Option<Entity<SearchBar>>,
    user_menu: Entity<UserMenu>,
    about_modal: Entity<AboutModal>,
    player: Entity<Player>,
    focus_handle: FocusHandle,
    _sidebar_subscription: Subscription,
    _header_subscriptions: Vec<Subscription>,
    _page_subscription: Option<Subscription>,
    _menu_subscription: Subscription,
    _drawer_subscription: Subscription,
    _player_bar_subscription: Subscription,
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
        let sidebar = cx.new(|cx| Sidebar::new(current_view.clone(), player.clone(), cx));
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
        let player_bar = cx.new(|cx| PlayerBar::new(player.clone(), cx));
        let player_bar_subscription =
            cx.subscribe(&player_bar, |this, _, ViewSelected(view), cx| {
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
        let mut layout = Self {
            history: NavigationHistory::new(current_view.clone()),
            sidebar,
            player_bar,
            drawer_view,
            playlist_view: None,
            favorites_view: None,
            is_favorites_pending: false,
            page: None,
            page_area: cx.new(|cx| PageArea::new(&player, cx)),
            search_bar: None,
            user_menu,
            about_modal: cx.new(AboutModal::new),
            player,
            focus_handle: cx.focus_handle(),
            _sidebar_subscription: subscription,
            _header_subscriptions: header_subscriptions,
            _page_subscription: None,
            _menu_subscription: menu_subscription,
            _drawer_subscription: drawer_subscription,
            _player_bar_subscription: player_bar_subscription,
            _library_subscription: library_subscription,
        };
        layout.show_current(cx);
        layout
    }

    pub(super) fn open_entry_view(&mut self, entry: MenuEntry, cx: &mut Context<Self>) {
        match entry {
            MenuEntry::Settings => self.open_settings(TabId::Playback, cx),
            MenuEntry::Shortcuts => {
                ShortcutsModal::global(cx).update(cx, |modal, cx| modal.open(cx))
            }
            MenuEntry::About => self.about_modal.update(cx, |modal, cx| modal.open(cx)),
        }
        cx.notify();
    }

    fn open_settings(&mut self, tab: TabId, cx: &mut Context<Self>) {
        SettingsHost::global(cx).update(cx, |host, cx| host.open(tab, cx));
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
        let sidebar = self.sidebar.read(cx);
        let page_area = match sidebar.is_fullscreen() {
            true => render_cached(sidebar.panel().clone(), window),
            false => render_cached(self.page_area.clone(), window),
        };
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(page_area.flex_1().min_h_0())
            .into_any_element();
        let layout = render_layout(
            &theme,
            render_sidebar(&self.sidebar, window, cx),
            content,
            render_cached(self.player_bar.clone(), window)
                .w_full()
                .h(px(PLAYER_BAR_HEIGHT))
                .flex_shrink_0(),
        )
        .relative()
        .track_focus(&self.focus_handle)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" && event.keystroke.modifiers == Modifiers::default()
            {
                shortcuts::dismiss_topmost(window, cx);
                return;
            }
            let Some(action) = shortcuts::resolve(event, &this.focus_handle, window, cx) else {
                return;
            };
            cx.stop_propagation();
            match action {
                ActionId::FocusSearch => {
                    search_shortcut.update(cx, |search_bar, cx| search_bar.focus_input(window, cx));
                }
                ActionId::ToggleShortcuts => {
                    this.user_menu.update(cx, |menu, cx| menu.close(cx));
                    ShortcutsModal::global(cx).update(cx, |modal, cx| modal.toggle(cx));
                }
                ActionId::NavigateBack => this.go_back(cx),
                ActionId::NavigateForward => this.go_forward(cx),
                ActionId::ToggleLibrary => this
                    .sidebar
                    .update(cx, |sidebar, cx| sidebar.toggle_collapsed(cx)),
                ActionId::WidenLibrary => this.sidebar.update(cx, |sidebar, cx| sidebar.widen(cx)),
                ActionId::NarrowLibrary => {
                    this.sidebar.update(cx, |sidebar, cx| sidebar.narrow(cx))
                }
                ActionId::ToggleLibraryFullscreen => this
                    .sidebar
                    .update(cx, |sidebar, cx| sidebar.toggle_fullscreen(cx)),
                _ => shortcuts::run(action, &this.player, window, cx),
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
        layout
            .child(
                render_cached(self.drawer_view.clone(), window)
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(px(PLAYER_BAR_HEIGHT)),
            )
            .child(ShortcutsModal::global(cx))
            .child(self.about_modal.clone())
    }
}

#[cfg(test)]
mod shortcut_tests;
#[cfg(test)]
mod tests;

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
