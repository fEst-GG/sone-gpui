use gpui_kit::{px, Bounds, Entity, TestAppContext, VisualTestContext};

use super::layout_class::{open_playing_layout_with_tracks, resize};
use super::{click, Layout};
use crate::collection::test_support::wait_until;
use crate::maximized_player::MaximizedPlayer;
use crate::now_playing::test_support::{advance_and_draw, draw, make_tracks};
use crate::now_playing::{Drawer, DrawerTab};
use crate::playback::Repeat;

const PLAYER_CONTROLS: [&str; 8] = [
    "seek-bar",
    "shuffle",
    "previous",
    "play-pause",
    "next",
    "repeat",
    "quality-badge",
    "volume-bar",
];

fn open_mobile_player(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (Entity<Layout>, &mut VisualTestContext) {
    let mut tracks = make_tracks(&[11, 12]);
    tracks[0].audio_quality = Some("LOSSLESS".into());
    let (layout, cx) = open_playing_layout_with_tracks(cx, tracks);
    resize(cx, width, height);
    (layout, cx)
}

fn open_from_mini_bar(cx: &mut VisualTestContext) {
    click(cx, "mini-bar-title");
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("drawer-panel")
            .zip(cx.debug_bounds("now-playing-drawer"))
            .is_some_and(|(panel, root)| panel.origin.y - root.origin.y <= px(0.5))
    });
}

fn selected_tab(cx: &mut VisualTestContext) -> DrawerTab {
    cx.update(|_, cx| Drawer::global(cx).read(cx).tab(cx))
}

#[gpui_kit::test]
fn the_mini_bar_opens_a_full_player_inside_the_window(cx: &mut TestAppContext) {
    for (width, height) in [(620., 680.), (420., 680.)] {
        let (_layout, cx) = open_mobile_player(cx, width, height);
        open_from_mini_bar(cx);

        assert_eq!(selected_tab(cx), DrawerTab::NowPlaying);
        let window = Bounds::from_corners(
            gpui_kit::point(px(0.), px(0.)),
            gpui_kit::point(px(width), px(height)),
        );
        for selector in PLAYER_CONTROLS {
            let bounds = cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("no {selector} at {width}x{height}"));
            assert!(
                window.contains(&bounds.origin) && window.contains(&bounds.bottom_right()),
                "{selector} {bounds:?} at {width}x{height}"
            );
        }
        let row = cx.debug_bounds("drawer-tabs").unwrap();
        let credits = cx.debug_bounds("drawer-tab-Credits").unwrap();
        assert!(credits.right() <= row.right(), "{credits:?} {row:?}");
        let cover = cx.debug_bounds("player-tab-cover").unwrap();
        assert_eq!(cover.size.width, cover.size.height);
        let panel = cx.debug_bounds("player-tab").unwrap();
        let volume = cx.debug_bounds("volume-bar").unwrap();
        assert!(volume.bottom() <= panel.bottom(), "{volume:?} {panel:?}");
        cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(false, cx)));
    }
}

#[gpui_kit::test]
fn the_player_buttons_act_on_the_player(cx: &mut TestAppContext) {
    let (layout, cx) = open_mobile_player(cx, 620., 680.);
    open_from_mini_bar(cx);
    let player = layout.read_with(cx, |layout, _| layout.player.clone());
    let current_id = |cx: &mut VisualTestContext| {
        player.read_with(cx, |player, _| player.current_track().map(|track| track.id))
    };

    click(cx, "next");
    wait_until(cx, |cx| current_id(cx) == Some(12));
    click(cx, "previous");
    wait_until(cx, |cx| current_id(cx) == Some(11));
    click(cx, "shuffle");
    assert!(player.read_with(cx, |player, _| player.is_shuffled()));
    click(cx, "repeat");
    assert_ne!(
        player.read_with(cx, |player, _| player.repeat()),
        Repeat::Off
    );
}

#[gpui_kit::test]
fn the_mini_bar_is_hidden_while_the_drawer_is_open(cx: &mut TestAppContext) {
    let (_layout, cx) = open_mobile_player(cx, 620., 680.);
    assert!(cx.debug_bounds("mini-bar").is_some());

    open_from_mini_bar(cx);
    assert!(cx.debug_bounds("mini-bar").is_none());
    let drawer = cx.debug_bounds("now-playing-drawer").unwrap();
    let tab_bar = cx.debug_bounds("tab-bar").unwrap();
    assert_eq!(drawer.bottom(), tab_bar.top());

    click(cx, "drawer-close");
    assert!(cx.debug_bounds("mini-bar").is_some());
}

#[gpui_kit::test]
fn the_now_playing_tab_exists_only_on_mobile(cx: &mut TestAppContext) {
    let (_layout, cx) = open_mobile_player(cx, 620., 680.);
    open_from_mini_bar(cx);
    assert!(cx.debug_bounds("drawer-tab-Now playing").is_some());
    let now_playing = cx.debug_bounds("drawer-tab-Now playing").unwrap();
    let queue = cx.debug_bounds("drawer-tab-Play queue").unwrap();
    assert!(now_playing.right() <= queue.left());

    resize(cx, 1600., 1000.);
    assert!(cx.debug_bounds("drawer-tab-Now playing").is_none());
    assert_eq!(selected_tab(cx), DrawerTab::Queue);
    assert!(cx.debug_bounds("player-tab").is_none());
    assert!(cx.debug_bounds("drawer-cover").is_some());
}

#[gpui_kit::test]
fn the_now_playing_tab_stays_selected_through_other_layouts_and_the_fullscreen_player(
    cx: &mut TestAppContext,
) {
    let (_layout, cx) = open_mobile_player(cx, 620., 680.);
    open_from_mini_bar(cx);

    for (width, height) in [(300., 330.), (1600., 1000.)] {
        resize(cx, width, height);
        resize(cx, 620., 680.);
        assert_eq!(selected_tab(cx), DrawerTab::NowPlaying, "{width}x{height}");
        assert!(cx.debug_bounds("player-tab").is_some());
    }
    for is_open in [true, false] {
        cx.update(|_, cx| {
            MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(is_open, cx))
        });
        draw(cx);
    }
    assert_eq!(selected_tab(cx), DrawerTab::NowPlaying);
}
