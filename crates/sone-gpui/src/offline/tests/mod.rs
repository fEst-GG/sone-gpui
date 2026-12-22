mod failures;
mod gapless;
mod interruption;
mod media_keys;
mod pages;
mod playback;
mod reports;
mod resume;
mod retries;
mod seeking;

use std::collections::HashSet;

use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AnyElement, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement,
    Render, Styled, TestAppContext, VisualTestContext, Window,
};
use sone_net::proxy::HostCaps;
use sone_net::ProxySettings;
use sone_store::OfflineCollection;
use sone_sync::{SyncMode, SyncScope};

use super::{Downloads, TrackDownload};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::library::FavoritesView;
use crate::menu::MenuHost;
use crate::navigation::{render_sidebar, AppView, Sidebar};
use crate::playback::Player;

struct Harness {
    sidebar: Entity<Sidebar>,
    page: AnyPage,
    host: Entity<MenuHost>,
}

type AnyPage = Box<dyn Fn() -> AnyElement>;

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .flex()
            .child(render_sidebar(&self.sidebar, window, cx))
            .child(div().flex_1().min_w_0().child((self.page)()))
            .child(self.host.clone())
    }
}

fn make_player(cx: &mut TestAppContext) -> Entity<Player> {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

fn open_page(cx: &mut TestAppContext, page: AnyPage) -> &mut VisualTestContext {
    let player = make_player(cx);
    let sidebar = cx.new(|cx| Sidebar::new(AppView::Home, player, cx));
    let host = cx.update(|cx| MenuHost::global(cx));
    let harness = cx.new(|_| Harness {
        sidebar,
        page,
        host,
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1600.), px(1200.)));
    redraw(cx);
    cx
}

fn open_favorites(
    cx: &mut TestAppContext,
    player: Entity<Player>,
) -> (Entity<FavoritesView>, &mut VisualTestContext) {
    let window = cx.add_empty_window();
    let view = window.update(|window, cx| cx.new(|cx| FavoritesView::new(player, window, cx)));
    let page = view.clone();
    let cx = open_page(cx, Box::new(move || page.clone().into_any_element()));
    (view, cx)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
}

fn wait_until_shown(cx: &mut VisualTestContext, selector: &'static str) {
    wait_until(cx, |cx| is_shown(cx, selector));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    wait_until_shown(cx, selector);
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    redraw(cx);
}

fn sync(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let sync = collection.sync(SyncMode::Delta, SyncScope::All);
        AppState::global(cx).block_on(sync).ok();
    });
    redraw(cx);
}

fn love(cx: &mut VisualTestContext, server: &FakeTidal, ids: &[u64]) {
    for id in ids {
        server.state().like("tracks", id);
    }
    sync(cx);
}

fn enable(cx: &mut VisualTestContext, collection: OfflineCollection) {
    cx.update(|_, cx| {
        let collections = AppState::global(cx).collection.clone();
        collections.enable_offline(&collection).unwrap();
    });
    sync(cx);
}

fn list_ready(cx: &mut VisualTestContext) -> HashSet<u64> {
    cx.update(|_, cx| {
        let downloads = Downloads::global(cx).read(cx);
        (1..10)
            .filter(|id| downloads.track(*id) == Some(TrackDownload::Ready))
            .collect()
    })
}

fn wait_until_ready(cx: &mut VisualTestContext, ids: &[u64]) {
    let ids: HashSet<u64> = ids.iter().copied().collect();
    wait_until(cx, |cx| list_ready(cx) == ids);
    redraw(cx);
}

pub(super) fn cut_connection(cx: &mut VisualTestContext) {
    cx.update(|_, cx| AppState::global(cx).http.block("no route"));
    sync(cx);
    wait_until_shown(cx, "offline-notice");
}

pub(super) fn restore_connection(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let caps = HostCaps::assume_all_present();
        let http = &AppState::global(cx).http;
        http.apply(&ProxySettings::default(), &caps).unwrap();
    });
    sync(cx);
}
