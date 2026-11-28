use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{point, px, size, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::{
    current_id, open_fixture, read_window_title, toggle, visual_of, window_count, Fixture,
};
use crate::collection::test_support::wait_until;
use crate::menu::MenuHost;
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::test_support::draw;
use crate::playback::Player;
use crate::toast::{ToastKind, Toaster};

pub(super) fn click(visual: &mut VisualTestContext, selector: &'static str) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    visual.simulate_click(bounds.center(), Modifiers::default());
    draw(visual);
}

pub(super) fn open_mini(
    cx: &mut TestAppContext,
    playing: &[u64],
    window: (f32, f32),
) -> (Fixture, VisualTestContext) {
    let fixture = open_fixture(cx, playing);
    toggle(&fixture, cx);
    let mut visual = visual_of(cx);
    visual.simulate_resize(size(px(window.0), px(window.1)));
    draw(&mut visual);
    (fixture, visual)
}

pub(super) fn read<T>(
    fixture: &Fixture,
    visual: &VisualTestContext,
    read: impl FnOnce(&Player) -> T,
) -> T {
    fixture.player.read_with(visual, |player, _| read(player))
}

#[gpui_kit::test]
fn the_buttons_drive_the_player(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1, 2, 3], (372., 196.));

    click(&mut visual, "mini-shuffle");
    assert!(read(&fixture, &visual, |player| player.is_shuffled()));
    click(&mut visual, "mini-shuffle");
    assert!(!read(&fixture, &visual, |player| player.is_shuffled()));

    let before = read(&fixture, &visual, |player| player.repeat());
    click(&mut visual, "mini-repeat");
    assert_ne!(read(&fixture, &visual, |player| player.repeat()), before);

    wait_until(&mut visual, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.is_playing())
    });
    click(&mut visual, "mini-play");
    assert!(!read(&fixture, &visual, |player| player.is_playing()));

    click(&mut visual, "mini-next");
    wait_until(&mut visual, |cx| current_id(&fixture, cx) == Some(2));
}

#[gpui_kit::test]
fn the_heart_adds_the_track_to_the_favorites_and_turns_into_the_filled_heart(
    cx: &mut TestAppContext,
) {
    let (_fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    assert!(visual.debug_bounds("mini-heart-false").is_some());

    click(&mut visual, "mini-heart-false");
    wait_until(&mut visual, |cx| {
        cx.debug_bounds("mini-heart-true").is_some()
    });
}

#[gpui_kit::test]
fn the_share_button_copies_the_link_of_the_track(cx: &mut TestAppContext) {
    let (_fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    click(&mut visual, "mini-share");
    let copied = visual.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("https://tidal.com/track/1/u"));
}

#[gpui_kit::test]
fn the_volume_button_opens_a_bar_that_sets_the_volume_and_a_second_click_closes_it(
    cx: &mut TestAppContext,
) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    assert!(visual.debug_bounds("mini-volume-bar").is_none());

    click(&mut visual, "mini-volume");
    click(&mut visual, "mini-volume");
    assert!(visual.debug_bounds("mini-volume-bar").is_none());

    click(&mut visual, "mini-volume");
    let bar = visual.debug_bounds("mini-volume-bar").unwrap();
    assert!(bar.size.width > bar.size.height);
    visual.simulate_click(
        point(bar.origin.x + bar.size.width * 0.25, bar.center().y),
        Modifiers::default(),
    );
    draw(&mut visual);
    let volume = read(&fixture, &visual, |player| player.volume());
    assert!((volume - 0.25).abs() < 0.05, "{volume}");
    visual.run_until_parked();
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-volume-bar").is_some());
}

#[gpui_kit::test]
fn the_volume_bar_is_vertical_with_full_at_the_top_from_a_height_of_180(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 204.));
    click(&mut visual, "mini-volume");
    let bar = visual.debug_bounds("mini-volume-bar").unwrap();
    assert!(bar.size.height > bar.size.width);

    visual.simulate_click(
        point(bar.center().x, bar.origin.y + bar.size.height * 0.25),
        Modifiers::default(),
    );
    draw(&mut visual);
    let volume = read(&fixture, &visual, |player| player.volume());
    assert!((volume - 0.75).abs() < 0.05, "{volume}");
}

#[gpui_kit::test]
fn the_volume_bar_closes_when_the_pointer_leaves_it(cx: &mut TestAppContext) {
    let (_fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    click(&mut visual, "mini-volume");
    let bar = visual.debug_bounds("mini-volume-bar").unwrap();
    visual.simulate_mouse_move(bar.center(), None, Modifiers::default());
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-volume-bar").is_some());

    visual.simulate_mouse_move(point(px(5.), px(5.)), None, Modifiers::default());
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-volume-bar").is_none());
}

#[gpui_kit::test]
fn the_volume_button_does_nothing_in_bit_perfect_mode(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    fixture.player.update(&mut visual, |player, cx| {
        player.apply_gapless_settings(
            crate::playback::GaplessSettings {
                is_gapless: false,
                is_exclusive: false,
                is_bit_perfect: true,
            },
            cx,
        )
    });
    draw(&mut visual);
    click(&mut visual, "mini-volume");
    assert!(visual.debug_bounds("mini-volume-bar").is_none());

    fixture.player.update(&mut visual, |player, cx| {
        player.apply_gapless_settings(
            crate::playback::GaplessSettings {
                is_gapless: false,
                is_exclusive: false,
                is_bit_perfect: false,
            },
            cx,
        )
    });
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-volume-bar").is_none());
}

pub(super) fn collect_views(visual: &mut VisualTestContext) -> Rc<RefCell<Vec<AppView>>> {
    let views = Rc::new(RefCell::new(Vec::new()));
    let log = views.clone();
    let menu_host = visual.update(|_, cx| MenuHost::global(cx));
    let subscription = visual.update(|_, cx| {
        cx.subscribe(&menu_host, move |_, ViewSelected(view), _| {
            log.borrow_mut().push(view.clone())
        })
    });
    std::mem::forget(subscription);
    views
}

#[gpui_kit::test]
fn the_title_the_artist_and_the_source_open_their_pages_in_the_main_layout(
    cx: &mut TestAppContext,
) {
    let fixture = open_fixture(cx, &[1]);
    let mut visual = visual_of(cx);
    let views = collect_views(&mut visual);

    for selector in ["mini-title", "mini-artist", "mini-source"] {
        toggle(&fixture, cx);
        visual.simulate_resize(size(px(372.), px(196.)));
        draw(&mut visual);
        click(&mut visual, selector);
        visual.run_until_parked();
        assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    }

    let views = views.borrow();
    assert_eq!(views.len(), 3);
    assert_eq!(
        views[0],
        AppView::Album {
            album_id: 901,
            title: "Album 1".into()
        }
    );
    assert_eq!(
        views[1],
        AppView::Artist {
            artist_id: 501,
            name: "Artist 1".into()
        }
    );
    let AppView::TrackFocus { view, track_id } = &views[2] else {
        panic!("the source did not focus the current track: {:?}", views[2]);
    };
    assert!(matches!(&**view, AppView::Playlist { playlist, .. } if playlist.uuid == "p"));
    assert_eq!(*track_id, 1);
}

#[gpui_kit::test]
fn the_art_brings_the_main_layout_back(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 196.));

    click(&mut visual, "mini-art");
    visual.run_until_parked();

    assert_eq!(window_count(cx), 1);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE"));
}

#[gpui_kit::test]
fn the_close_button_brings_the_main_layout_back(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    let close = visual.debug_bounds("mini-close").unwrap();
    visual.simulate_click(close.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(window_count(cx), 1);
    assert!(!fixture.mini.read_with(cx, |mini, _| mini.is_open()));
    assert_eq!(read_window_title(cx).as_deref(), Some("SONE"));
}

#[gpui_kit::test]
fn a_playback_error_shows_for_four_seconds(cx: &mut TestAppContext) {
    let (_fixture, mut visual) = open_mini(cx, &[1], (372., 196.));
    assert!(visual.debug_bounds("mini-error").is_none());

    visual.update(|_, cx| Toaster::show("Playback error", ToastKind::Error, cx));
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-error").is_some());

    visual
        .executor()
        .advance_clock(Duration::from_secs(4) + Duration::from_millis(1));
    visual.run_until_parked();
    draw(&mut visual);
    assert!(visual.debug_bounds("mini-error").is_none());
}

#[gpui_kit::test]
fn dragging_the_volume_bar_keeps_it_open(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 204.));
    click(&mut visual, "mini-volume");
    let bar = visual.debug_bounds("mini-volume-bar").unwrap();
    let start = point(bar.center().x, bar.origin.y + bar.size.height * 0.5);
    let end = point(bar.center().x, bar.origin.y + bar.size.height * 0.2);

    visual.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    draw(&mut visual);
    visual.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    draw(&mut visual);
    visual.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    draw(&mut visual);
    visual.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    visual.run_until_parked();
    draw(&mut visual);

    assert!(visual.debug_bounds("mini-volume-bar").is_some());
    let volume = read(&fixture, &visual, |player| player.volume());
    assert!(volume > 0.7, "{volume}");
}

#[gpui_kit::test]
fn the_volume_bar_is_drawn_above_the_buttons_it_covers(cx: &mut TestAppContext) {
    let (fixture, mut visual) = open_mini(cx, &[1], (372., 160.));
    click(&mut visual, "mini-volume");
    let bar = visual.debug_bounds("mini-volume-bar").unwrap();
    let shuffle = visual.debug_bounds("mini-shuffle").unwrap();
    let covered = point(shuffle.center().x, bar.center().y);
    assert!(bar.contains(&covered), "bar {bar:?} shuffle {shuffle:?}");
    let was_shuffled = read(&fixture, &visual, |player| player.is_shuffled());

    visual.simulate_click(covered, Modifiers::default());
    draw(&mut visual);

    assert_eq!(
        read(&fixture, &visual, |player| player.is_shuffled()),
        was_shuffled
    );
}
