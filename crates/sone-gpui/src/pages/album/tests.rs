use fake_tidal::Fault;
use std::time::Duration;

use gpui_kit::{
    div, px, size, AnyView, AppContext, Context, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, StatefulInteractiveElement, Styled, TestAppContext, Window,
};
use serde_json::json;

use super::AlbumView;
use crate::collection::test_support::{connect_library, wait_until};
use crate::pages::loading::LoadState;
use crate::pages::test_support::{
    assert_retry_reloads, click, fail_page_once, is_shown, open_page, open_player, read_bounds,
};
use crate::pages::PageScroll;
use crate::toast::{ToastKind, Toaster};
use crate::window_layout::AdaptiveLayout;

fn open_album(cx: &mut TestAppContext) -> &mut gpui_kit::VisualTestContext {
    open_album_page(
        cx,
        json!({ "album": { "id": 5, "title": "Discovery" }, "tracks": [] }),
    )
}

fn open_album_page(
    cx: &mut TestAppContext,
    page: serde_json::Value,
) -> &mut gpui_kit::VisualTestContext {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            PageScroll(ScrollHandle::new()),
            None,
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));
    cx
}

mod sticky;

#[gpui_kit::test]
fn adding_an_album_from_its_header_reaches_the_library(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let cx = open_album(cx);
    assert!(is_shown(cx, "Add"));

    click(cx, "Add");

    wait_until(cx, |_| server.state().is_liked("albums", 5));
    assert!(is_shown(cx, "Added"));
}

#[gpui_kit::test]
fn a_rejected_album_add_is_rolled_back_with_a_toast(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next("POST", "favorites/albums", Fault::Status(500, "{}".into()));
    let cx = open_album(cx);

    click(cx, "Add");

    let list_toasts = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
    };
    wait_until(cx, |cx| !list_toasts(cx).is_empty());
    assert_eq!(
        list_toasts(cx),
        [(ToastKind::Error, "Failed to update library".to_string())]
    );
    wait_until(cx, |cx| is_shown(cx, "Add"));
    assert!(!server.state().is_liked("albums", 5));
}

#[gpui_kit::test]
fn the_more_button_of_an_album_header_opens_its_menu(cx: &mut TestAppContext) {
    let cx = open_album(cx);

    click(cx, "More");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn an_album_loads_behind_a_control_bar_and_eight_track_rows(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            PageScroll(ScrollHandle::new()),
            None,
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });

    assert!(is_shown(cx, "skeleton-detail-controls"));
    assert!(is_shown(cx, "skeleton-detail-row-7"));
    assert!(!is_shown(cx, "skeleton-detail-row-8"));
    assert!(!is_shown(cx, "skeleton-detail-filter"));
}

#[gpui_kit::test]
fn the_detail_skeleton_uses_the_mobile_side_padding(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            PageScroll(ScrollHandle::new()),
            None,
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());
    view.update(cx, |view, cx| {
        view.state = LoadState::Loading;
        cx.notify();
    });
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(620.), px(680.)), cx)
        })
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let row = cx.debug_bounds("skeleton-detail-row-0").unwrap();
    let harness_padding = px(16.);
    assert_eq!(row.left(), harness_padding + px(16.));
}

#[gpui_kit::test]
fn the_first_track_row_starts_51_pixels_below_the_column_header(cx: &mut TestAppContext) {
    let cx = open_album_page(
        cx,
        json!({
            "album": { "id": 5, "title": "Discovery" },
            "tracks": [{ "id": 1, "title": "One", "duration": 60 }],
        }),
    );

    let header = read_bounds(cx, "track-header");
    let row = read_bounds(cx, "track-row-0");

    assert_eq!(f32::from(row.origin.y - header.origin.y), 51.);
}

#[gpui_kit::test]
fn the_download_toggle_of_an_album_header_enables_its_offline_copy(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let cx = open_album_page(
        cx,
        json!({
            "album": { "id": 5, "title": "Discovery" },
            "tracks": [{ "id": 1, "title": "One", "duration": 60 }],
        }),
    );
    let list_enabled_collections = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|_, cx| {
            let collection = crate::backend::AppState::global(cx).collection.clone();
            collection.store().offline_collections().unwrap()
        })
    };
    assert!(is_shown(cx, "playlist-Download"));

    click(cx, "playlist-Download");

    wait_until(cx, |cx| {
        list_enabled_collections(cx) == [sone_store::OfflineCollection::Album(5)]
    });
    assert!(is_shown(cx, "playlist-Downloading") || is_shown(cx, "playlist-Downloaded"));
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

fn open_focused_album(
    cx: &mut TestAppContext,
    focus_track_id: u64,
) -> (
    gpui_kit::Entity<AlbumView>,
    ScrollHandle,
    &mut gpui_kit::VisualTestContext,
) {
    let player = open_player(cx);
    let handle = ScrollHandle::new();
    let scroll = PageScroll(handle.clone());
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            scroll,
            Some(focus_track_id),
            cx,
        )
    });
    let page: AnyView = view.clone().into();
    let scroller = cx.new(|_| ScrollingPage {
        handle: handle.clone(),
        page,
    });
    let cx = open_page(cx, scroller.into());
    (view, handle, cx)
}

fn forty_tracks() -> serde_json::Value {
    let tracks: Vec<_> = (1..=40)
        .map(|id| json!({ "id": id, "title": format!("Song {id}"), "duration": 60 }))
        .collect();
    json!({ "album": { "id": 5, "title": "Discovery" }, "tracks": tracks })
}

fn load_album(
    view: &gpui_kit::Entity<AlbumView>,
    page: serde_json::Value,
    cx: &mut gpui_kit::VisualTestContext,
) {
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| !matches!(view.state, LoadState::Loading))
    });
    view.update(cx, |view, cx| view.apply(Ok(page), cx));
    for _ in 0..4 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
    }
}

#[gpui_kit::test]
fn a_focused_track_is_scrolled_into_view_once_the_album_arrives(cx: &mut TestAppContext) {
    let (view, handle, cx) = open_focused_album(cx, 30);
    assert_eq!(handle.offset().y, px(0.));

    load_album(&view, forty_tracks(), cx);

    let row = read_bounds(cx, "track-row-29");
    let viewport = handle.bounds();
    assert!(handle.offset().y < px(0.));
    assert!(row.top() >= viewport.top() && row.bottom() <= viewport.bottom());
    let inset = px(cx.update(|_, cx| crate::pages::detail_header::page_sticky_height(cx)));
    let visible_center = viewport.top() + inset + (viewport.size.height - inset) / 2.;
    let centered = (row.center().y - visible_center).abs();
    assert!(centered < px(2.), "row is {centered:?} from the center");
}

#[gpui_kit::test]
fn a_focused_track_is_highlighted_and_the_highlight_ends(cx: &mut TestAppContext) {
    let (view, _, cx) = open_focused_album(cx, 3);
    load_album(&view, forty_tracks(), cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        Some(3)
    );

    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
}

#[gpui_kit::test]
fn a_track_missing_from_the_album_leaves_it_at_the_top_without_a_highlight(
    cx: &mut TestAppContext,
) {
    let (view, handle, cx) = open_focused_album(cx, 999);

    load_album(&view, forty_tracks(), cx);

    assert_eq!(handle.offset().y, px(0.));
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
}

#[gpui_kit::test]
fn an_album_opened_without_a_focused_track_is_not_highlighted(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let handle = ScrollHandle::new();
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            PageScroll(handle.clone()),
            None,
            cx,
        )
    });
    let cx = open_page(cx, view.clone().into());

    load_album(&view, forty_tracks(), cx);

    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
    assert_eq!(handle.offset().y, px(0.));
}

#[test]
fn the_highlight_starts_as_the_translucent_theme_color_and_fades_out() {
    use crate::pages::track_focus::fade_highlight;
    let base = gpui_kit::Rgba {
        r: 0.2,
        g: 0.4,
        b: 0.6,
        a: 0.3,
    };

    assert_eq!(fade_highlight(base, 0.), base);
    assert_eq!(fade_highlight(base, 0.5), base);
    let faded_color = fade_highlight(base, 0.8);
    assert!(faded_color.a > 0. && faded_color.a < base.a);
    assert_eq!(fade_highlight(base, 1.).a, 0.);
}

#[gpui_kit::test]
fn a_failed_album_offers_a_retry_that_requests_it_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let page = json!({ "rows": [{ "modules": [{
        "type": "ALBUM_HEADER",
        "album": { "id": 5, "title": "Discovery" }
    }] }] });
    fail_page_once(&server, "/v1/pages/album", page);
    let player = open_player(cx);
    let view = cx.new(|cx| {
        AlbumView::new(
            5,
            "Discovery".into(),
            player,
            PageScroll(ScrollHandle::new()),
            None,
            cx,
        )
    });
    let cx = open_page(cx, view.into());

    assert_retry_reloads(cx, &server, "/v1/pages/album");
    assert!(is_shown(cx, "Add"));
}
