use gpui_kit::{point, px, size, App, TestAppContext, VisualTestContext};

use super::{
    click, hover, open, scroll, Fixture, CARET_BLINK_INTERVAL, ROW_POSITION, SIDEBAR_POSITION,
};
use crate::collection::Library;
use crate::mini_player::MiniPlayer;
use crate::now_playing::{Drawer, DrawerTab};
use crate::offline::Downloads;
use crate::pages::CurrentUser;
use crate::window_layout::AdaptiveLayout;

#[gpui_kit::test]
fn a_change_redraws_only_the_area_that_shows_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.play(&[1, 2, 3], cx);
    fixture.show_favorites(cx);
    hover(point(px(700.), px(20.)), cx);
    type Change = fn(&Fixture, &mut VisualTestContext);
    let cases: [(&str, Change, &[&str]); 7] = [
        (
            "position",
            |fixture, cx| {
                fixture
                    .player
                    .update(cx, |player, cx| player.apply_polled_position(2., cx))
            },
            &["player bar"],
        ),
        ("row hover", |_, cx| hover(ROW_POSITION, cx), &["page"]),
        ("page scroll", |_, cx| scroll(ROW_POSITION, cx), &["page"]),
        (
            "sidebar hover",
            |_, cx| {
                hover(SIDEBAR_POSITION, cx);
            },
            &["sidebar", "page"],
        ),
        (
            "sidebar scroll",
            |_, cx| scroll(SIDEBAR_POSITION, cx),
            &["sidebar"],
        ),
        (
            "layout",
            |fixture, cx| fixture.layout.update(cx, |_, cx| cx.notify()),
            &[],
        ),
        (
            "size class",
            |_, cx| {
                cx.update(|_, cx| {
                    AdaptiveLayout::global(cx).update(cx, |layout, cx| {
                        layout.apply_viewport_size(size(px(1278.), px(698.)), cx)
                    })
                })
            },
            &["sidebar", "page", "player bar"],
        ),
    ];
    for (label, change, expected) in cases {
        let redrawn = fixture.list_redrawn(cx, |cx| change(&fixture, cx));
        assert_eq!(redrawn, expected, "{label}");
    }
}

#[gpui_kit::test]
fn a_position_leaves_the_open_drawer_and_the_page_below_it_alone(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.play(&[1, 2, 3], cx);
    for tab in [DrawerTab::Queue, DrawerTab::Lyrics] {
        fixture.open_drawer(tab, cx);

        let redrawn = fixture.list_redrawn(cx, |cx| {
            fixture
                .player
                .update(cx, |player, cx| player.apply_polled_position(2., cx))
        });

        assert_eq!(redrawn, ["player bar"], "{tab:?}");
    }
}

#[gpui_kit::test]
fn a_changed_model_redraws_every_area_that_reads_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.play(&[1, 2, 3], cx);
    type Change = fn(&Fixture, &mut App);
    let cases: [(&str, Change, &[&str]); 5] = [
        (
            "player",
            |fixture, cx| fixture.player.update(cx, |_, cx| cx.notify()),
            &["page", "player bar", "drawer"],
        ),
        (
            "library",
            |_, cx| Library::global(cx).update(cx, |_, cx| cx.notify()),
            &["sidebar", "page", "player bar"],
        ),
        (
            "downloads",
            |_, cx| Downloads::global(cx).update(cx, |_, cx| cx.notify()),
            &["sidebar", "page"],
        ),
        (
            "drawer",
            |_, cx| Drawer::global(cx).update(cx, |_, cx| cx.notify()),
            &["player bar", "drawer"],
        ),
        (
            "mini player",
            |_, cx| MiniPlayer::global(cx).update(cx, |_, cx| cx.notify()),
            &["player bar"],
        ),
    ];
    for (label, change, expected) in cases {
        let redrawn = fixture.list_redrawn(cx, |cx| cx.update(|_, cx| change(&fixture, cx)));
        assert_eq!(redrawn, expected, "{label}");
    }
}

#[gpui_kit::test]
fn a_blinking_caret_redraws_the_page_of_its_filter(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.show_favorites(cx);
    click("filter-input", cx);
    cx.executor().advance_clock(CARET_BLINK_INTERVAL);

    let redrawn = fixture.list_redrawn(cx, |cx| cx.executor().advance_clock(CARET_BLINK_INTERVAL));

    assert_eq!(redrawn, ["page"]);
}

#[gpui_kit::test]
fn a_new_user_redraws_everything_that_links_to_own_playlists(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.play(&[1, 2, 3], cx);
    fixture.open_drawer(DrawerTab::Queue, cx);

    let redrawn = fixture.list_redrawn(cx, |cx| {
        cx.update(|_, cx| cx.set_global(CurrentUser(Some(1))))
    });

    assert_eq!(redrawn, ["page", "player bar", "drawer"]);
}
