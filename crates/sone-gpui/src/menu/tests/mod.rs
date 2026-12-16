mod albums;
mod editing;
mod opening;
mod pins;
mod removal;
mod save_for_later;

use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Bounds, Context, Entity, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, Render, Styled, TestAppContext,
    VisualTestContext, Window,
};
use sone_sync::{SyncMode, SyncScope};

use super::{MenuAnchor, MenuHost, MenuTarget, TrackTarget};
use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::library::PlaylistView;
use crate::navigation::PlaylistSummary;
use crate::playback::Player;
use crate::toast::{ToastKind, Toaster};

const WINDOW_WIDTH: f32 = 1200.;
const WINDOW_HEIGHT: f32 = 800.;

struct Harness {
    playlist_view: Option<Entity<PlaylistView>>,
    toaster: Entity<Toaster>,
    menu_host: Entity<MenuHost>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .children(self.playlist_view.clone())
            .child(self.toaster.clone())
            .child(self.menu_host.clone())
    }
}

fn open_window(
    cx: &mut TestAppContext,
    playlist_view: Option<Entity<PlaylistView>>,
) -> &mut VisualTestContext {
    let harness = cx.new(|cx| Harness {
        playlist_view,
        toaster: Toaster::global(cx),
        menu_host: MenuHost::global(cx),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)));
    redraw(cx);
    cx
}

fn open_playlist<'a>(
    cx: &'a mut TestAppContext,
    server: &FakeTidal,
    items: &[u64],
) -> &'a mut VisualTestContext {
    server.state().add_playlist("p", "Road", items);
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..PlaylistSummary::default()
    };
    let view = cx.new(|cx| {
        let mut view = PlaylistView::new(playlist, true, player, cx);
        view.load_tracks(cx);
        view
    });
    let cx = open_window(cx, Some(view));
    sync_account(cx);
    let unavailable_track_ids = server.state().unavailable_track_ids.clone();
    let shown_count = items
        .iter()
        .filter(|id| !unavailable_track_ids.contains(id))
        .count();
    let last_row: &'static str = format!("track-row-{}", shown_count - 1).leak();
    wait_until(cx, |cx| {
        redraw(cx);
        cx.debug_bounds(last_row).is_some()
    });
    cx
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn sync_account(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx)
            .block_on(async move { collection.sync(SyncMode::Delta, SyncScope::All).await })
            .unwrap();
    });
    cx.run_until_parked();
}

fn find(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    redraw(cx);
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not shown"))
}

fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = find(cx, selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    redraw(cx);
}

fn right_click(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position,
        click_count: 1,
        ..MouseDownEvent::default()
    });
    redraw(cx);
}

fn list_toasts(cx: &mut VisualTestContext) -> Vec<(ToastKind, String)> {
    cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
}

fn wait_for_toast(cx: &mut VisualTestContext, kind: ToastKind, message: &str) {
    wait_until(cx, |cx| {
        list_toasts(cx).contains(&(kind, message.to_string()))
    });
}

fn make_track(id: u64) -> TrackTarget {
    TrackTarget {
        track: serde_json::from_value(serde_json::json!({
            "id": id,
            "title": format!("tracks {id}"),
            "duration": 180,
            "artist": { "id": 1, "name": "Artist" },
            "mixes": { "TRACK_MIX": "radio" },
        }))
        .unwrap(),
        playlist: None,
    }
}

fn open_track_menu(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.update(|window, cx| {
        let target = MenuTarget::Track(Box::new(make_track(7)));
        MenuHost::open(target, MenuAnchor::Cursor(position), window, cx);
    });
    finish_animations(cx);
}

fn finish_animations(cx: &mut VisualTestContext) {
    redraw(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    redraw(cx);
}
