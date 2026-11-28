use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AnyView, AppContext, Bounds, Context, Entity, InteractiveElement,
    IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render,
    ScrollDelta, ScrollEvent, ScrollHandle, StatefulInteractiveElement, Styled, TestAppContext,
    VisualTestContext, Window,
};

use serde_json::json;
use sone_store::Favorite;
use sone_sync::{SyncMode, SyncScope};
use tidal_client::tidal_api::FavoriteKind;

use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::collection::Library;
use crate::menu::MenuHost;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;
use crate::toast::Toaster;

struct Harness {
    pages: Vec<AnyView>,
    menu_host: Entity<MenuHost>,
    toaster: Entity<Toaster>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .p_4()
            .children(self.pages.clone())
            .child(self.toaster.clone())
            .child(self.menu_host.clone())
    }
}

pub(crate) fn open_player(cx: &mut TestAppContext) -> Entity<Player> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    if !cx.update(|cx| cx.has_global::<AppState>()) {
        open_library(cx, |_| {});
    }
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

pub(crate) fn open_page(cx: &mut TestAppContext, page: AnyView) -> &mut VisualTestContext {
    let (_, cx) = cx.add_window_view(|window, cx| {
        let harness = cx.new(|cx| Harness {
            pages: vec![page],
            menu_host: MenuHost::global(cx),
            toaster: Toaster::global(cx),
        });
        Root::new(harness, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

struct ScrollingPage {
    handle: ScrollHandle,
    page: AnyView,
}

impl Render for ScrollingPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("scrolling-page")
            .h(px(500.))
            .overflow_y_scroll()
            .track_scroll(&self.handle)
            .child(self.page.clone())
    }
}

pub(crate) fn open_scrolling_page(
    cx: &mut TestAppContext,
    page: AnyView,
    handle: ScrollHandle,
) -> &mut VisualTestContext {
    let scroller = cx.new(|_| ScrollingPage { handle, page });
    open_page(cx, scroller.into())
}

pub(crate) fn scroll_page_by(cx: &mut VisualTestContext, distance: f32) {
    scroll_page_at(cx, point(px(600.), px(300.)), distance);
}

pub(crate) fn scroll_page_at(cx: &mut VisualTestContext, position: Point<Pixels>, distance: f32) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-distance))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(crate) fn is_inside(
    cx: &mut VisualTestContext,
    selector: &'static str,
    area: Bounds<Pixels>,
) -> bool {
    let bounds = cx.debug_bounds(selector).expect(selector);
    area.contains(&bounds.origin) && bounds.bottom() <= area.bottom()
}

pub(crate) fn collect_views<T: gpui_kit::EventEmitter<ViewSelected> + 'static>(
    entity: &Entity<T>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<AppView>>> {
    let selected_views = Rc::new(RefCell::new(Vec::new()));
    let log = selected_views.clone();
    let subscription = cx.update(|_, cx| {
        cx.subscribe(entity, move |_, ViewSelected(view), _| {
            log.borrow_mut().push(view.clone())
        })
    });
    std::mem::forget(subscription);
    selected_views
}

pub(crate) fn read_bounds(cx: &mut VisualTestContext, selector: &str) -> gpui_kit::Bounds<Pixels> {
    let selector: &'static str = Box::leak(selector.to_string().into_boxed_str());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

pub(super) fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector).is_some()
}

pub(super) fn hover(cx: &mut VisualTestContext, at: gpui_kit::Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn right_click(cx: &mut VisualTestContext, at: gpui_kit::Point<Pixels>) {
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: at,
        click_count: 1,
        ..Default::default()
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(crate) fn click(cx: &mut VisualTestContext, selector: &str) {
    let selector: &'static str = Box::leak(selector.to_string().into_boxed_str());
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(crate) fn fail_page_once(server: &fake_tidal::FakeTidal, path: &str, page: serde_json::Value) {
    server.state().pages.insert(path.to_string(), page);
    server.fail_next(
        "GET",
        path,
        fake_tidal::Fault::Status(500, "{}".to_string()),
    );
}

pub(crate) fn assert_error_centered(cx: &mut VisualTestContext, retry_selector: &str) {
    let center = read_bounds(cx, retry_selector).center();
    assert!((center.x - px(600.)).abs() < px(80.), "{center:?}");
    assert!(center.y > px(400.) && center.y < px(560.), "{center:?}");
}

pub(crate) fn assert_retry_reloads(
    cx: &mut VisualTestContext,
    server: &fake_tidal::FakeTidal,
    path: &str,
) {
    wait_until(cx, |cx| is_shown(cx, "retry"));
    assert_eq!(server.requests_to("GET", path).len(), 1);
    assert_error_centered(cx, "retry");

    click(cx, "retry");

    wait_until(cx, |cx| {
        !is_shown(cx, "retry") && server.requests_to("GET", path).len() == 2
    });
}

pub(crate) fn store_loved_tracks(cx: &mut TestAppContext, server: &fake_tidal::FakeTidal) {
    for id in [1, 2] {
        server.state().like("tracks", id);
    }
    cx.update(|cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx)
            .block_on(async move { collection.sync(SyncMode::Delta, SyncScope::All).await })
            .unwrap();
    });
    cx.run_until_parked();
    let rows: Vec<Favorite> = [(1, "Beta", "2026-01-01"), (2, "Alpha", "2026-01-03")]
        .into_iter()
        .map(|(id, title, added_at)| Favorite {
            id: id.to_string(),
            added_at: added_at.to_string(),
            item: json!({
                "id": id,
                "title": title,
                "duration": 180,
                "artist": { "id": 1, "name": "Artist" },
            }),
        })
        .collect();
    cx.update(|cx| {
        Library::global(cx).update(cx, |library, cx| {
            let store = library.collection().store();
            store.upsert_favorites(FavoriteKind::Track, &rows).unwrap();
            library.restore(cx);
        })
    });
    cx.run_until_parked();
}
