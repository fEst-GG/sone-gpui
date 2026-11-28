use gpui_kit::{px, size, TestAppContext, VisualTestContext};

use super::open_playlist;
use crate::pages::measure::ContentWidth;
use crate::window_layout::AdaptiveLayout;

const SHORT_PAGE_HEIGHT: f32 = 698. - 32. - 64. - 90.;

fn apply_window_size(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| {
            layout.apply_viewport_size(size(px(width), px(height)), cx)
        })
    });
}

fn read_top(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    cx.debug_bounds(selector).expect(selector).origin.y.into()
}

#[gpui_kit::test]
fn a_short_window_shows_three_track_rows_below_the_header(cx: &mut TestAppContext) {
    let (_, cx) = open_playlist(cx);
    apply_window_size(cx, 1278., 698.);
    cx.simulate_resize(size(px(1278.), px(SHORT_PAGE_HEIGHT + 90.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let cover = cx.debug_bounds("detail-cover").unwrap();
    assert_eq!(cover.size, size(px(140.), px(140.)));
    let actions = cx.debug_bounds("playlist-Share").unwrap();
    let filter = cx.debug_bounds("filter-input").unwrap();
    assert!(actions.bottom() < filter.top(), "{actions:?} {filter:?}");
    let third_row = cx.debug_bounds("track-row-2").unwrap();
    assert!(
        f32::from(third_row.bottom()) <= SHORT_PAGE_HEIGHT,
        "{third_row:?}"
    );
}

#[gpui_kit::test]
fn a_tall_window_keeps_the_header(cx: &mut TestAppContext) {
    let (_, cx) = open_playlist(cx);
    apply_window_size(cx, 1920., 1080.);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let tops =
        ["detail-cover", "filter-input", "track-row-0"].map(|selector| read_top(cx, selector));
    assert_eq!(tops, [33., 383.5, 485.]);
}

#[gpui_kit::test]
fn a_narrow_page_drops_the_artist_column_from_the_playlist_header(cx: &mut TestAppContext) {
    let (view, cx) = open_playlist(cx);
    assert!(cx.debug_bounds("sort-Artist").is_some());

    cx.update(|window, cx| ContentWidth::set(window, 414., cx));
    view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("sort-Name").is_some());
    assert!(cx.debug_bounds("sort-Artist").is_none());
    assert!(cx.debug_bounds("sort-Album").is_none());
}
