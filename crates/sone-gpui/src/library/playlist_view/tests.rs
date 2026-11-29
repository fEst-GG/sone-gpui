mod header;
mod height_change;
mod loading;
mod playback;
mod sticky;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement,
    Render, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, Window,
};
use sone_sync::{SyncMode, SyncScope};
use tidal_client::settings::MotionSettings;
use tidal_client::tidal_api::TidalTrack;

use super::PlaylistView;
use crate::animation::Motion;
use crate::appearance::DerivedTheme;
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, open_library, wait_until};
use crate::collection::{Library, PlaylistItemRemoved};
use crate::library::filter_input::FILTER_HEIGHT;
use crate::library::track_list::{COLUMN_HEADER_HEIGHT, HEADER_HEIGHT};
use crate::navigation::{AppView, PlaylistSummary, SidebarParts, ViewSelected};
use crate::pages::track_focus::TrackFocus;
use crate::playback::Player;
use crate::shell::render_layout;
use crate::toast::{ToastKind, Toaster};

const TRACK_COUNT: usize = 200;

pub(super) struct Harness {
    pub(super) playlist_view: Entity<PlaylistView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div().size_full().child(render_layout(
            &theme,
            SidebarParts {
                slot: div().w(px(280.)),
                overlay: None,
            },
            div()
                .flex_1()
                .min_h_0()
                .child(self.playlist_view.clone())
                .into_any_element(),
            div().h(px(90.)),
        ))
    }
}

pub(super) fn make_tracks() -> Vec<TidalTrack> {
    (0..TRACK_COUNT)
        .map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": format!("Track {id}"),
                "duration": 180,
                "artist": { "id": 500 + id, "name": format!("Artist {id}") },
                "album": { "id": 900 + id, "title": format!("Album {id}") },
            }))
            .unwrap()
        })
        .collect()
}

pub(super) fn open_playlist(
    cx: &mut TestAppContext,
) -> (Entity<PlaylistView>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "playlist".into(),
        title: "Long".into(),
        number_of_tracks: Some(TRACK_COUNT as u32),
        ..Default::default()
    };
    let playlist_view = cx.new(|cx| {
        let mut view = PlaylistView::new(playlist, true, player, cx);
        view.tracks = make_tracks();
        view.is_loading = false;
        view
    });
    let harness = cx.new(|_| Harness {
        playlist_view: playlist_view.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (playlist_view, cx)
}

#[gpui_kit::test]
fn the_first_row_starts_101_and_a_half_pixels_below_the_filter_text(cx: &mut TestAppContext) {
    let (_, cx) = open_playlist(cx);

    let filter = cx.debug_bounds("filter-input").unwrap();
    let row = cx.debug_bounds("track-row-0").unwrap();

    assert_eq!(f32::from(row.origin.y - filter.origin.y), 101.5);
}

#[gpui_kit::test]
fn the_page_gradient_spans_the_whole_list_and_scrolls_with_it(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);
    let top = cx.debug_bounds("list-backdrop").unwrap();
    let list_height = HEADER_HEIGHT + FILTER_HEIGHT + 16. + COLUMN_HEADER_HEIGHT + 60. * 200.;
    assert_eq!(f32::from(top.size.height), list_height);

    cx.simulate_event(ScrollEvent {
        position: point(px(700.), px(500.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    playlist_view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let scrolled = cx.debug_bounds("list-backdrop").unwrap();
    assert_eq!(f32::from(top.origin.y - scrolled.origin.y), 600.);
}

#[gpui_kit::test]
fn a_wheel_over_the_track_list_scrolls_the_playlist(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);
    assert!(cx.debug_bounds("track-row-0").is_some());
    assert!(cx.debug_bounds("track-row-12").is_none());

    cx.simulate_event(ScrollEvent {
        position: point(px(700.), px(500.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    playlist_view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(
        cx.debug_bounds("track-row-12").is_some(),
        "row 12 is still outside the viewport after scrolling"
    );
}

#[gpui_kit::test]
fn a_wheel_notch_over_the_playlist_moves_it_186_pixels(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);

    cx.simulate_event(ScrollEvent {
        position: point(px(700.), px(500.)),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    });

    let target = playlist_view.read_with(cx, |view, _| view.smooth_scroll.target_offset());
    assert_eq!(target, -186.);
}

#[gpui_kit::test]
fn a_click_on_an_artist_opens_the_artist_instead_of_playing(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);
    let selected_views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let selected_views = selected_views.clone();
        cx.subscribe(&playlist_view, move |_, ViewSelected(view), _| {
            selected_views.borrow_mut().push(view.clone());
        })
    });
    let link = cx.debug_bounds("artist-link-500-0").unwrap();

    cx.simulate_click(link.center(), Modifiers::default());

    assert_eq!(
        *selected_views.borrow(),
        vec![AppView::Artist {
            artist_id: 500,
            name: "Artist 0".into(),
        }]
    );
}

#[gpui_kit::test]
fn the_filter_keeps_the_original_numbers_and_targets_of_the_matching_rows(cx: &mut TestAppContext) {
    let (playlist_view, cx) = open_playlist(cx);
    let filter_bounds = cx.debug_bounds("filter-input").expect("filter input");
    cx.simulate_click(filter_bounds.center(), Modifiers::default());
    cx.simulate_input("track 17");
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("track-row-17").is_some());
    assert!(cx.debug_bounds("track-row-18").is_none());
    playlist_view.read_with(cx, |view, _| {
        assert_eq!(view.row_count(), 11);
        assert_eq!(view.resolve_position(0), 17);
        assert_eq!(view.resolve_position(1), 170);
        assert_eq!(view.tracks[view.resolve_position(1)].id, 170);
    });
}

pub(super) fn open_server_playlist<'a>(
    cx: &'a mut TestAppContext,
    server: &FakeTidal,
    is_user_playlist: bool,
) -> (Entity<PlaylistView>, &'a mut VisualTestContext) {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let playlist_view = cx.new(|cx| {
        let mut view = PlaylistView::new(playlist, is_user_playlist, player, cx);
        view.load_tracks(cx);
        view
    });
    let harness = cx.new(|_| Harness {
        playlist_view: playlist_view.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    let item_count = server.state().playlists["p"].items.len();
    wait_until(cx, |cx| {
        playlist_view.read_with(cx, |view, _| view.tracks.len() == item_count)
    });
    redraw(cx);
    (playlist_view, cx)
}

pub(super) fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn list_track_ids(view: &Entity<PlaylistView>, cx: &mut VisualTestContext) -> Vec<u64> {
    view.read_with(cx, |view, _| view.tracks.iter().map(|t| t.id).collect())
}

fn sync_account(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        AppState::global(cx).block_on(async move {
            collection
                .sync(SyncMode::Delta, SyncScope::All)
                .await
                .unwrap();
        });
    });
}

#[gpui_kit::test]
fn tracks_changed_elsewhere_are_shown_after_a_sync(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10, 20]);
    let (view, cx) = open_server_playlist(cx, &server, true);
    sync_account(cx);
    server.state().edit_playlist("p", |playlist| {
        playlist.items = vec![30, 10];
        playlist.title = "Highway".into();
    });

    sync_account(cx);

    wait_until(cx, |cx| list_track_ids(&view, cx) == [30, 10]);
    view.read_with(cx, |view, _| {
        assert_eq!(view.playlist.title, "Highway");
        assert_eq!(view.server_indices, [0, 1]);
    });
}

#[gpui_kit::test]
fn the_header_heart_adds_a_playlist_of_someone_else(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10]);
    let (_, cx) = open_server_playlist(cx, &server, false);

    let heart = cx.debug_bounds("playlist-Add").unwrap();
    cx.simulate_click(heart.center(), Modifiers::default());
    redraw(cx);

    assert!(cx.debug_bounds("playlist-Added").is_some());
    wait_until(cx, |_| server.state().is_liked("playlists", "p"));
}

#[gpui_kit::test]
fn a_rejected_change_of_access_is_undone(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.state().add_playlist("p", "Road", &[10]);
    server.fail_next("PATCH", "/playlists/p", Fault::Status(403, "{}".into()));
    let held_reply = server.hold_next("PATCH", "/playlists/p");
    let (_, cx) = open_server_playlist(cx, &server, true);

    let access = cx.debug_bounds("playlist-Private").unwrap();
    cx.simulate_click(access.center(), Modifiers::default());
    redraw(cx);
    assert!(cx.debug_bounds("playlist-Public").is_some());

    held_reply.release();
    wait_until(cx, |cx| {
        redraw(cx);
        cx.debug_bounds("playlist-Private").is_some()
    });
    cx.update(|_, cx| {
        assert_eq!(
            Toaster::global(cx).read(cx).messages(),
            [(ToastKind::Error, "Failed to update playlist".to_string())]
        );
    });
}

#[gpui_kit::test]
fn a_removed_track_leaves_the_list_before_the_reload(cx: &mut TestAppContext) {
    let (view, cx) = open_playlist(cx);
    view.update(cx, |view, _| {
        view.server_indices = (0..TRACK_COUNT as u32).collect();
        view.etag = Some("7".into());
    });

    cx.update(|_, cx| {
        Library::global(cx).update(cx, |_, cx| {
            cx.emit(PlaylistItemRemoved {
                uuid: "playlist".into(),
                index: 1,
            })
        });
    });

    view.read_with(cx, |view, _| {
        assert_eq!(view.tracks[1].id, 2);
        assert_eq!(view.server_indices[..3], [0, 1, 2]);
        assert_eq!(view.server_indices.len(), TRACK_COUNT - 1);
        assert_eq!(view.etag, None);
    });
}

#[gpui_kit::test]
fn the_filter_placeholder_is_shown_only_while_the_filter_is_empty(cx: &mut TestAppContext) {
    let (_, cx) = open_playlist(cx);
    let filter = cx.debug_bounds("filter-input").unwrap();
    let placeholder = cx.debug_bounds("input-placeholder").unwrap();
    assert_eq!(placeholder.size, filter.size);

    cx.simulate_click(filter.center(), Modifiers::default());
    cx.simulate_input("a");
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("input-placeholder").is_none());
}

#[gpui_kit::test]
fn the_highlight_lasts_as_long_as_the_motion_duration_scales_it(cx: &mut TestAppContext) {
    let (view, cx) = open_playlist(cx);
    cx.update(|_, cx| {
        Motion::apply(
            MotionSettings {
                duration_ms: 500,
                ..MotionSettings::default()
            },
            cx,
        )
    });

    view.update(cx, |view, cx| {
        view.focus = TrackFocus::new(Some(150));
        view.start_track_focus(true, cx);
    });
    cx.executor().advance_clock(Duration::from_millis(4900));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        Some(150)
    );

    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
}

#[gpui_kit::test]
fn a_focused_track_keeps_its_highlight_for_the_authored_time_at_zero_duration(
    cx: &mut TestAppContext,
) {
    let (view, cx) = open_playlist(cx);
    cx.update(|_, cx| {
        Motion::apply(
            MotionSettings {
                duration_ms: 0,
                ..MotionSettings::default()
            },
            cx,
        )
    });

    view.update(cx, |view, cx| {
        view.focus = TrackFocus::new(Some(150));
        view.start_track_focus(true, cx);
    });
    cx.executor().advance_clock(Duration::from_millis(16));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        Some(150)
    );

    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
}

#[gpui_kit::test]
fn a_focused_playlist_track_is_highlighted_and_the_highlight_ends(cx: &mut TestAppContext) {
    let (view, cx) = open_playlist(cx);

    view.update(cx, |view, cx| {
        view.focus = TrackFocus::new(Some(150));
        view.start_track_focus(true, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        Some(150)
    );
    assert!(view.read_with(cx, |view, _| view.scroll_handle().offset().y) < px(0.));

    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.focus.highlighted_id()),
        None
    );
}
