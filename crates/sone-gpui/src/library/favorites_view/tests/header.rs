use gpui_kit::{point, px, size, Bounds, TestAppContext, VisualTestContext};
use tidal_client::tidal_api::FavoriteKind;

use super::{apply_window_size, click, mark_synced, open_view, settle, store_favorites};
use crate::collection::test_support::open_library;
use crate::pages::measure::ContentWidth;

const SHORT_PAGE_HEIGHT: f32 = 698. - 32. - 64. - 90.;

fn open_loved_tracks(cx: &mut TestAppContext) -> &mut VisualTestContext {
    open_library(cx, |store| {
        let rows: Vec<(u64, String, String)> = (1..=12)
            .map(|id| (id, format!("Song {id}"), format!("2026-01-{id:02}")))
            .collect();
        let rows: Vec<(u64, &str, &str)> = rows
            .iter()
            .map(|(id, title, added_at)| (*id, title.as_str(), added_at.as_str()))
            .collect();
        store_favorites(store, FavoriteKind::Track, &rows);
    });
    mark_synced(cx);
    open_view(cx).1
}

fn read_bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<f32> {
    let bounds = cx.debug_bounds(selector).expect(selector);
    Bounds {
        origin: point(bounds.origin.x.into(), bounds.origin.y.into()),
        size: size(bounds.size.width.into(), bounds.size.height.into()),
    }
}

fn make_bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<f32> {
    Bounds {
        origin: point(x, y),
        size: size(width, height),
    }
}

#[gpui_kit::test]
fn a_short_window_shows_track_rows_below_the_header(cx: &mut TestAppContext) {
    let cx = open_loved_tracks(cx);
    apply_window_size(cx, 1278., 698.);
    cx.simulate_resize(size(px(1000.), px(SHORT_PAGE_HEIGHT)));
    settle(cx);

    let first_row = read_bounds(cx, "track-row-3");
    assert!(first_row.origin.y <= 370., "{first_row:?}");
    let rows = ["track-row-3", "track-row-4", "track-row-5", "track-row-6"];
    let visible_rows = rows
        .into_iter()
        .filter_map(|selector| cx.debug_bounds(selector))
        .filter(|row| f32::from(row.bottom()) <= SHORT_PAGE_HEIGHT)
        .count();
    assert!(visible_rows >= 2, "{visible_rows} rows");
}

#[gpui_kit::test]
fn the_mobile_header_keeps_the_tabs_below_the_controls(cx: &mut TestAppContext) {
    let cx = open_loved_tracks(cx);
    apply_window_size(cx, 620., 680.);
    cx.simulate_resize(size(px(620.), px(680.)));
    settle(cx);

    let controls = read_bounds(cx, "favorites-play");
    let tabs = read_bounds(cx, "favorites-Tracks");
    assert!(
        tabs.origin.y > controls.bottom(),
        "tabs must start below the header controls, tabs y {} vs controls bottom {}",
        tabs.origin.y,
        controls.bottom()
    );
}

#[gpui_kit::test]
fn the_mobile_page_content_lines_up_at_the_side_padding(cx: &mut TestAppContext) {
    const MOBILE_SIDE_PADDING: f32 = 16.;
    let cx = open_loved_tracks(cx);
    apply_window_size(cx, 620., 680.);
    cx.simulate_resize(size(px(620.), px(680.)));
    settle(cx);

    let lefts = ["favorites-play", "favorites-Tracks", "track-cover-3"]
        .map(|selector| read_bounds(cx, selector).origin.x);

    assert_eq!(lefts, [MOBILE_SIDE_PADDING; 3]);

    apply_window_size(cx, 1278., 900.);
    cx.simulate_resize(size(px(1278.), px(900.)));
    settle(cx);
    let desktop_lefts =
        ["favorites-play", "favorites-Tracks"].map(|selector| read_bounds(cx, selector).origin.x);
    assert_eq!(desktop_lefts, [32.; 2]);
}

#[gpui_kit::test]
fn the_mobile_video_cards_start_at_the_side_padding(cx: &mut TestAppContext) {
    const MOBILE_SIDE_PADDING: f32 = 16.;
    open_library(cx, |store| {
        store_favorites(store, FavoriteKind::Video, &[(1, "Clip", "2026-01-01")]);
    });
    mark_synced(cx);
    let (_, cx) = open_view(cx);
    click(cx, "favorites-Videos");
    apply_window_size(cx, 620., 680.);
    cx.simulate_resize(size(px(620.), px(680.)));
    settle(cx);

    assert_eq!(
        read_bounds(cx, "video-card-1").origin.x,
        MOBILE_SIDE_PADDING
    );
}

#[gpui_kit::test]
fn the_header_adapts_to_short_desktop_and_mobile_windows(cx: &mut TestAppContext) {
    let cx = open_loved_tracks(cx);
    let cases = [
        ((1278., 698.), 140.),
        ((940., 500.), 140.),
        ((840., 700.), 140.),
        ((620., 680.), 128.),
        ((1278., 900.), 232.),
    ];
    for ((width, height), cover_size) in cases {
        apply_window_size(cx, width, height);
        settle(cx);
        let cover = read_bounds(cx, "detail-cover");
        assert_eq!(cover.size, size(cover_size, cover_size), "{width}x{height}");
    }
}

#[gpui_kit::test]
fn a_tall_window_keeps_the_header(cx: &mut TestAppContext) {
    let cx = open_loved_tracks(cx);
    apply_window_size(cx, 1278., 698.);
    settle(cx);
    apply_window_size(cx, 1920., 1080.);
    settle(cx);

    let header = [
        "detail-cover",
        "favorites-play",
        "favorites-shuffle",
        "favorites-Tracks",
        "track-row-3",
    ]
    .map(|selector| read_bounds(cx, selector));
    assert_eq!(
        header,
        [
            make_bounds(32., 32., 232., 232.),
            make_bounds(32., 316., 108., 42.5),
            make_bounds(152., 316., 133., 42.5),
            make_bounds(32., 426.5, 83., 38.),
            make_bounds(32., 528., 1326., 60.),
        ]
    );
}

#[gpui_kit::test]
fn a_narrow_page_drops_the_artist_column_from_the_loved_tracks_header(cx: &mut TestAppContext) {
    let cx = open_loved_tracks(cx);
    assert!(cx.debug_bounds("sort-Artist").is_some());

    cx.update(|window, cx| ContentWidth::set(window, 414., cx));
    cx.refresh().unwrap();
    settle(cx);

    assert!(cx.debug_bounds("sort-Name").is_some());
    assert!(cx.debug_bounds("sort-Artist").is_none());
}
