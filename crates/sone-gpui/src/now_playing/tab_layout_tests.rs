use gpui_kit::{px, TestAppContext};

use super::tab_tests::{make_credits_json, make_track_with_mix, open_tab, serve_mix, wait_for};
use super::test_support::make_tracks;
use super::DrawerTab;
use fake_tidal::Fault;

const GUTTER_PX: f32 = 10.;
const SIDE_PADDING_PX: f32 = 24.;
const CREDIT_ROW_PITCH_PX: f32 = 16. * 2. + 4. + 16.5 + 24.375 + 1.;

#[gpui_kit::test]
fn the_credit_rows_are_spaced_as_in_the_tailwind_classes(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(
        cx,
        make_tracks(&[1]).remove(0),
        DrawerTab::Credits,
        |server| {
            server.fail_next(
                "GET",
                "/tracks/1/credits",
                Fault::Status(200, make_credits_json()),
            );
        },
    );
    wait_for(cx, "credit-row-Producer");

    let artists = cx.debug_bounds("credit-row-Artists").unwrap();
    let album = cx.debug_bounds("credit-row-Album").unwrap();
    let producer = cx.debug_bounds("credit-row-Producer").unwrap();

    assert!((album.origin.y - artists.origin.y - px(CREDIT_ROW_PITCH_PX)).abs() < px(0.5));
    assert!((producer.origin.y - album.origin.y - px(CREDIT_ROW_PITCH_PX)).abs() < px(0.5));
}

fn make_track_ids(count: u64) -> Vec<u64> {
    (21..21 + count).collect()
}

#[gpui_kit::test]
fn a_long_suggested_list_leaves_the_scrollbar_gutter_free(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        serve_mix(server, &make_track_ids(30));
    });
    wait_for(cx, "suggested-row-0");
    wait_for(cx, "suggested-row-29");
    super::test_support::draw(cx);

    let scroll = cx.debug_bounds("suggested-scroll").unwrap();
    let row = cx.debug_bounds("suggested-row-0").unwrap();

    assert_eq!(
        row.right(),
        scroll.right() - px(SIDE_PADDING_PX + GUTTER_PX)
    );
}

#[gpui_kit::test]
fn a_short_suggested_list_reserves_no_gutter(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        serve_mix(server, &[21, 22]);
    });
    wait_for(cx, "suggested-row-1");

    let scroll = cx.debug_bounds("suggested-scroll").unwrap();
    let row = cx.debug_bounds("suggested-row-0").unwrap();

    assert_eq!(row.right(), scroll.right() - px(SIDE_PADDING_PX));
}
