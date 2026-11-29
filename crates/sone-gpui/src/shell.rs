use gpui_kit::*;

use crate::about_modal::AboutModal;
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::header::{render_header, EntryOpened, LogOutRequested, MenuEntry, SearchBar, UserMenu};
use crate::library::{FavoritesView, PlaylistView};
use crate::menu::MenuHost;
use crate::mini_player::MiniView;
use crate::navigation::{AppView, NavigationHistory, Sidebar, ViewSelected};
use crate::now_playing::DrawerView;
use crate::pages::{CurrentUser, Page};
use crate::playback::Player;
use crate::player_bar::PlayerBar;
use crate::privileges::{OtherDevice, OtherDeviceBar};
use crate::redraw::render_cached;
use crate::settings_sheet::{SettingsHost, TabId};
use crate::shortcuts::{self, ActionId};
use crate::shortcuts_modal::ShortcutsModal;
use crate::tv::TvMode;
use crate::window_layout::{AdaptiveLayout, ClassScene, LayoutClass, Shell};

mod class_scene;
mod deep_link;
mod desktop;
mod mobile;
mod navigation;
mod page_area;
pub(crate) mod pointer_exit;
mod root;
mod session_retry;
mod tiny;

#[cfg(test)]
pub use desktop::render_layout;
use mobile::MobileShell;
use page_area::PageArea;
pub use root::RootView;

pub struct LoggedOut;

pub struct Layout {
    history: NavigationHistory,
    sidebar: Entity<Sidebar>,
    player_bar: Entity<PlayerBar>,
    other_device_bar: Entity<OtherDeviceBar>,
    drawer_view: Entity<DrawerView>,
    playlist_view: Option<Entity<PlaylistView>>,
    favorites_view: Option<Entity<FavoritesView>>,
    is_favorites_pending: bool,
    favorites_focus_track_id: Option<u64>,
    page: Option<Page>,
    page_area: Entity<PageArea>,
    search_bar: Option<Entity<SearchBar>>,
    user_menu: Entity<UserMenu>,
    about_modal: Entity<AboutModal>,
    player: Entity<Player>,
    focus_handle: FocusHandle,
    mobile: MobileShell,
    tiny_view: Option<Entity<MiniView>>,
    _sidebar_subscription: Subscription,
    _header_subscriptions: Vec<Subscription>,
    _page_subscription: Option<Subscription>,
    _menu_subscription: Subscription,
    _drawer_subscription: Subscription,
    _player_bar_subscription: Subscription,
    _library_subscription: Subscription,
    _other_device_subscription: Subscription,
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
                if !TvMode::global(cx).read(cx).is_on() {
                    this.navigate(view.clone(), cx);
                }
            });
        let library_subscription = cx.subscribe(&Library::global(cx), |this, _, change, cx| {
            this.leave_removed_view(change, cx);
        });
        let drawer_view = cx.new(|cx| DrawerView::new(player.clone(), cx));
        let drawer_subscription = cx.subscribe(&drawer_view, |this, _, ViewSelected(view), cx| {
            this.navigate(view.clone(), cx);
        });
        let player_bar = cx.new(|cx| PlayerBar::new(player.clone(), cx));
        let other_device_bar = cx.new(|cx| OtherDeviceBar::new(player.clone(), cx));
        let other_device_subscription =
            cx.observe(&OtherDevice::global(cx), |_, _, cx| cx.notify());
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
        let mobile = MobileShell::new(&player, cx);
        let mut layout = Self {
            history: NavigationHistory::new(current_view.clone()),
            sidebar,
            player_bar,
            other_device_bar,
            drawer_view,
            playlist_view: None,
            favorites_view: None,
            is_favorites_pending: false,
            favorites_focus_track_id: None,
            page: None,
            page_area: cx.new(|cx| PageArea::new(&player, cx)),
            search_bar: None,
            user_menu,
            about_modal: cx.new(AboutModal::new),
            player,
            focus_handle: cx.focus_handle(),
            mobile,
            tiny_view: None,
            _sidebar_subscription: subscription,
            _header_subscriptions: header_subscriptions,
            _page_subscription: None,
            _menu_subscription: menu_subscription,
            _drawer_subscription: drawer_subscription,
            _player_bar_subscription: player_bar_subscription,
            _library_subscription: library_subscription,
            _other_device_subscription: other_device_subscription,
        };
        layout.show_current(cx);
        layout
    }

    pub(super) fn open_entry_view(&mut self, entry: MenuEntry, cx: &mut Context<Self>) {
        match entry {
            MenuEntry::Settings => self.open_settings(TabId::Playback, cx),
            MenuEntry::TvMode => TvMode::global(cx).update(cx, |mode, cx| mode.set_on(true, cx)),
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
        #[cfg(test)]
        crate::redraw::record_render(cx);
        let theme = *DerivedTheme::global(cx);
        if self.is_favorites_pending {
            self.show_favorites(window, cx);
        }
        let search_bar = self.ensure_search_bar(window, cx);
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }
        let class = AdaptiveLayout::global(cx).read(cx).class();
        let is_mobile = class.uses_mobile_shell();
        let is_tiny = class == LayoutClass::Tiny;
        let scene = ClassScene::read(cx);
        if scene.is_some() {
            window.request_animation_frame();
        }
        if !is_tiny && scene.is_none_or(|scene| scene.previous_shell() != Shell::Tiny) {
            self.tiny_view = None;
        }
        let search_shortcut = search_bar.clone();
        let title: SharedString = match self.history.current() {
            view @ AppView::Search { .. } => view.title(),
            _ => SharedString::default(),
        };
        let actions = self.render_header_actions(scene.as_ref(), &search_bar, &theme, cx);
        let header = render_header(
            title,
            actions,
            self.user_menu.clone(),
            Box::new(cx.listener(|this, _, _, cx| this.go_back(cx))),
            Box::new(cx.listener(|this, _, _, cx| this.go_forward(cx))),
            &theme,
        );
        let (layout, drawer_inset) = match (is_tiny, is_mobile) {
            (true, _) => (self.render_tiny(scene.as_ref(), window, cx), 0.),
            (_, true) => self.render_mobile(header, search_bar, scene.as_ref(), &theme, window, cx),
            _ => self.render_desktop(header, scene.as_ref(), &theme, window, cx),
        };
        let leaving_chrome = scene
            .map(|scene| self.render_leaving_chrome(&scene, window, cx))
            .unwrap_or_default();
        let layout = layout
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && event.keystroke.modifiers == Modifiers::default()
                {
                    shortcuts::dismiss_topmost(window, cx);
                    return;
                }
                let Some(action) = shortcuts::resolve(event, &this.focus_handle, window, cx) else {
                    return;
                };
                cx.stop_propagation();
                match action {
                    ActionId::FocusSearch
                    | ActionId::ToggleLibrary
                    | ActionId::WidenLibrary
                    | ActionId::NarrowLibrary
                    | ActionId::ToggleLibraryFullscreen
                        if is_tiny => {}
                    ActionId::FocusSearch if is_mobile => this.open_search(window, cx),
                    ActionId::ToggleLibrary
                    | ActionId::WidenLibrary
                    | ActionId::NarrowLibrary
                    | ActionId::ToggleLibraryFullscreen
                        if is_mobile => {}
                    ActionId::FocusSearch => {
                        search_shortcut
                            .update(cx, |search_bar, cx| search_bar.focus_input(window, cx));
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
                    ActionId::WidenLibrary => {
                        this.sidebar.update(cx, |sidebar, cx| sidebar.widen(cx))
                    }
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
            .children(leaving_chrome)
            .children((!is_tiny).then(|| {
                render_cached(self.drawer_view.clone(), window)
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(px(drawer_inset))
            }))
            .child(ShortcutsModal::global(cx))
            .child(self.about_modal.clone())
    }
}

#[cfg(test)]
mod shortcut_tests;
#[cfg(test)]
mod tests;
