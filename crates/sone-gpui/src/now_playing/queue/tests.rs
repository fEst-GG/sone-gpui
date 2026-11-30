use gpui_kit::{
    point, px, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use sone_sync::{SyncMode, SyncScope};

use crate::backend::AppState;
use crate::collection::test_support::wait_until;
use crate::collection::Library;
use crate::menu::MenuHost;
use crate::navigation::AppView;
use crate::now_playing::test_support::{advance_and_draw, draw, make_tracks, open_layout, Fixture};
use crate::now_playing::Drawer;
use crate::toast::{ToastKind, Toaster};

pub(super) fn open_queue<'a>(
    cx: &'a mut TestAppContext,
    playing: &[u64],
    manual: &[u64],
) -> (Fixture, &'a mut VisualTestContext) {
    let (fixture, cx) = open_layout(cx, playing);
    if !manual.is_empty() {
        fixture.player.update(cx, |player, cx| {
            player.add_to_queue(make_tracks(manual), cx)
        });
    }
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("drawer-panel")
            .is_some_and(|panel| panel.origin.y < px(0.5))
    });
    (fixture, cx)
}

pub(super) fn queue_ids(fixture: &Fixture, cx: &VisualTestContext) -> (Vec<u64>, usize) {
    fixture.player.read_with(cx, |player, _| {
        let manual: Vec<u64> = player.manual_queue().iter().map(|e| e.track.id).collect();
        let context = player.context_queue().iter().map(|e| e.track.id);
        let count = manual.len();
        (manual.into_iter().chain(context).collect(), count)
    })
}

pub(super) fn current_id(fixture: &Fixture, cx: &VisualTestContext) -> Option<u64> {
    fixture
        .player
        .read_with(cx, |player, _| player.current_track().map(|track| track.id))
}

pub(super) fn center(cx: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"))
        .center()
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = center(cx, selector);
    cx.simulate_click(position, Modifiers::default());
    draw(cx);
}

pub(super) fn press_and_move(
    cx: &mut VisualTestContext,
    source: &'static str,
    target: Point<Pixels>,
) {
    let start = center(cx, source);
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(start.x, start.y + px(6.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
    draw(cx);
}

pub(super) fn release(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    draw(cx);
}

#[gpui_kit::test]
fn the_queue_lists_the_sections_with_rows_of_56_pixels(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_queue(cx, &[1, 2, 3], &[9]);

    assert!(cx.debug_bounds("now-playing-row-0").is_some());
    assert!(cx.debug_bounds("queue-clear").is_some());
    let first = cx.debug_bounds("queue-item-0").unwrap();
    let second = cx.debug_bounds("queue-item-1").unwrap();
    assert_eq!(first.size.height, px(56.));
    assert_eq!(second.origin.y - first.origin.y, px(56. + 52.));
    assert!(cx.debug_bounds("queue-divider-source").is_some());
}

#[gpui_kit::test]
fn clicking_a_queue_row_plays_it_and_removes_it_from_the_queue(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3], &[]);
    assert_eq!(queue_ids(&fixture, cx).0, [2, 3]);

    click(cx, "queue-row-1");

    wait_until(cx, |cx| current_id(&fixture, cx) == Some(3));
    assert_eq!(queue_ids(&fixture, cx).0, [2]);
}

#[gpui_kit::test]
fn the_remove_button_takes_a_row_out_without_playing_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3], &[]);

    click(cx, "queue-row-remove-0");

    assert_eq!(queue_ids(&fixture, cx).0, [3]);
    assert_eq!(current_id(&fixture, cx), Some(1));
}

#[gpui_kit::test]
fn clear_empties_the_queue_but_keeps_the_current_track(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3], &[9]);

    click(cx, "queue-clear");

    assert!(queue_ids(&fixture, cx).0.is_empty());
    assert_eq!(current_id(&fixture, cx), Some(1));
    assert!(cx.debug_bounds("queue-item-0").is_none());
    assert!(cx.debug_bounds("now-playing-row-0").is_some());
}

#[gpui_kit::test]
fn an_unavailable_row_says_so_and_does_not_play(cx: &mut TestAppContext) {
    let (fixture, cx) = open_layout(cx, &[1]);
    let mut tracks = make_tracks(&[2]);
    tracks[0].stream_ready = Some(false);
    fixture
        .player
        .update(cx, |player, cx| player.add_to_queue(tracks, cx));
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("queue-row-0").is_some()
            && cx
                .debug_bounds("drawer-panel")
                .is_some_and(|panel| panel.origin.y < px(0.5))
    });

    click(cx, "queue-row-0");

    assert_eq!(current_id(&fixture, cx), Some(1));
    cx.update(|_, cx| {
        let messages = Toaster::global(cx).read(cx).messages();
        assert_eq!(
            messages,
            [(ToastKind::Info, "Track unavailable".to_string())]
        );
    });
}

fn current_view(fixture: &Fixture, cx: &VisualTestContext) -> AppView {
    fixture
        .layout
        .read_with(cx, |layout, _| layout.current_view().clone())
}

fn is_drawer_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| Drawer::global(cx).read(cx).is_open())
}

#[gpui_kit::test]
fn the_source_in_the_heading_opens_its_page_and_closes_the_drawer(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2], &[]);
    assert!(cx.debug_bounds("queue-divider-source").is_none());

    click(cx, "queue-next-source");

    assert!(matches!(
        current_view(&fixture, cx),
        AppView::Playlist { playlist, .. } if playlist.uuid == "p"
    ));
    assert!(!is_drawer_open(cx));
}

#[gpui_kit::test]
fn a_manual_queue_replaces_the_source_heading_and_the_divider_names_the_source(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = open_queue(cx, &[1, 2], &[9]);
    assert!(cx.debug_bounds("queue-next-source").is_none());

    click(cx, "queue-divider-source");

    assert!(matches!(
        current_view(&fixture, cx),
        AppView::Playlist { .. }
    ));
}

#[gpui_kit::test]
fn the_artist_and_album_links_open_their_pages(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2], &[]);

    click(cx, "artist-link-502-0");
    assert!(matches!(
        current_view(&fixture, cx),
        AppView::Artist { artist_id: 502, .. }
    ));
    assert!(!is_drawer_open(cx));

    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.debug_bounds("queue-row-album-0").is_some()
            && cx
                .debug_bounds("drawer-panel")
                .is_some_and(|panel| panel.origin.y < px(0.5))
    });
    click(cx, "queue-row-album-0");
    assert!(matches!(
        current_view(&fixture, cx),
        AppView::Album { album_id: 902, .. }
    ));
}

#[gpui_kit::test]
fn the_history_lists_the_played_tracks_and_plays_one_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2, 3], &[]);
    assert!(cx.debug_bounds("history-row-0").is_none());
    fixture
        .player
        .update(cx, |player, cx| player.play_queue_entry(0, cx));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        current_id(&fixture, cx) == Some(2) && cx.debug_bounds("history-row-0").is_some()
    });

    click(cx, "history-row-0");

    wait_until(cx, |cx| current_id(&fixture, cx) == Some(1));
}

#[gpui_kit::test]
fn the_heart_loves_the_track_and_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2], &[]);

    click(cx, "heart-2-false");

    wait_until(cx, |_| fixture.server.state().is_liked("tracks", "2"));
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
            == [(ToastKind::Success, "Added to Loved tracks".to_string())]
    });
    assert!(cx.debug_bounds("heart-2-true").is_some());
}

#[gpui_kit::test]
fn a_right_click_opens_the_track_menu(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_queue(cx, &[1, 2], &[]);
    let position = center(cx, "queue-row-0");

    cx.simulate_event(gpui_kit::MouseDownEvent {
        position,
        button: MouseButton::Right,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });

    assert!(cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn a_row_that_cannot_play_offline_stays_put_when_clicked(cx: &mut TestAppContext) {
    let (fixture, cx) = open_queue(cx, &[1, 2], &[]);
    cx.update(|_, cx| AppState::global(cx).http.block("no route"));
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let sync = collection.sync(SyncMode::Delta, SyncScope::All);
        AppState::global(cx).block_on(sync).ok();
    });
    wait_until(cx, |cx| {
        advance_and_draw(cx);
        cx.update(|_, cx| Library::global(cx).read(cx).is_unreachable())
    });

    click(cx, "queue-row-0");

    assert_eq!(current_id(&fixture, cx), Some(1));
    assert_eq!(queue_ids(&fixture, cx).0, [2]);
}

#[gpui_kit::test]
fn the_scroll_position_survives_a_change_of_the_queue(cx: &mut TestAppContext) {
    let ids: Vec<u64> = (1..=60).collect();
    let (fixture, cx) = open_queue(cx, &ids, &[]);
    let view = center(cx, "queue-view");
    cx.simulate_event(ScrollEvent {
        position: view,
        delta: ScrollDelta::Pixels(point(px(0.), px(-900.))),
        ..Default::default()
    });
    draw(cx);
    let scroll_offset = cx
        .debug_bounds("queue-item-19")
        .map(|bounds| bounds.origin.y);
    assert!(scroll_offset.is_some_and(|y| y < px(800.)));

    fixture
        .player
        .update(cx, |player, cx| player.remove_from_queue(0, cx));
    draw(cx);

    let after = cx
        .debug_bounds("queue-item-19")
        .map(|bounds| bounds.origin.y);
    assert!(after.is_some_and(|y| (y - scroll_offset.unwrap()).abs() < px(1.)));
}
