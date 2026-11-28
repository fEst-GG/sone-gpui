use gpui_kit::base::Root;
use gpui_kit::{
    point, px, size, AppContext, Modifiers, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};

use super::{open_server_playlist, redraw, Harness};
use crate::collection::test_support::{connect_library, wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::library::playlist_view::PlaylistView;
use crate::navigation::PlaylistSummary;
use crate::playback::Player;
use crate::window_layout::AdaptiveLayout;

fn scroll_by(cx: &mut VisualTestContext, distance: f32) {
    cx.simulate_event(ScrollEvent {
        position: point(px(500.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-distance))),
        ..Default::default()
    });
    redraw(cx);
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    redraw(cx);
}

#[gpui_kit::test]
fn the_sticky_play_button_resumes_a_paused_playlist(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let _held_stream = server.hold_next("GET", PLAYBACK_MANIFEST_QUERY);
    let items: Vec<u64> = (1..=40).collect();
    server.state().add_playlist("p", "Road", &items);
    let (view, cx) = open_server_playlist(cx, &server, true);
    let player = view.read_with(cx, |view, _| view.player.clone());
    let read_playback = |cx: &mut VisualTestContext| {
        player.read_with(cx, |player, _| {
            let track_id = player.current_track().map(|track| track.id);
            (track_id, player.is_playing())
        })
    };
    click(cx, "playlist-play");
    click(cx, "playlist-play");
    assert_eq!(read_playback(cx), (Some(1), false));
    assert!(cx.debug_bounds("sticky-header").is_none());

    scroll_by(cx, 600.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    let play = cx
        .debug_bounds("playlist-bar-play")
        .expect("the sticky play");
    assert!(bar.contains(&play.center()));
    let sort = cx.debug_bounds("sort-Name").expect("the column header");
    assert!(bar.contains(&sort.center()));
    click(cx, "playlist-bar-play");

    assert_eq!(read_playback(cx), (Some(1), true));
}

#[gpui_kit::test]
fn the_sticky_controls_fit_each_layout_class(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=40).collect();
    server.state().add_playlist("p", "Road", &items);
    let (_, cx) = open_server_playlist(cx, &server, true);
    let cases = [
        (
            (1400., 900.),
            [
                "playlist-bar-shuffle",
                "playlist-Download",
                "playlist-Share",
            ],
        ),
        (
            (1000., 800.),
            ["playlist-bar-shuffle", "playlist-Download", ""],
        ),
        ((620., 680.), ["", "", ""]),
    ];
    for ((width, height), expected) in cases {
        let viewport = size(px(width), px(height));
        cx.update(|_, cx| {
            AdaptiveLayout::global(cx)
                .update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
        });
        cx.simulate_resize(viewport);
        scroll_by(cx, -5000.);
        scroll_by(cx, 600.);

        let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
        let play = cx.debug_bounds("playlist-bar-play").expect("play");
        let more = cx.debug_bounds("playlist-More").expect("more");
        assert!(play.right() < more.left(), "{width}");
        assert!(more.right() <= bar.right(), "{width}");
        let shown = [
            "playlist-bar-shuffle",
            "playlist-Download",
            "playlist-Share",
        ]
        .map(|selector| match cx.debug_bounds(selector) {
            Some(_) => selector,
            None => "",
        });
        assert_eq!(shown, expected, "{width}");
    }
}

#[gpui_kit::test]
fn the_column_header_leaves_the_sticky_header_after_the_tracks(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let items: Vec<u64> = (1..=20).collect();
    server.state().add_playlist("p", "Road", &items);
    server
        .state()
        .edit_playlist("p", |playlist| playlist.recommended = (100..130).collect());
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..Default::default()
    };
    let view = cx.new(|cx| {
        let mut view = PlaylistView::new(playlist, true, player, cx);
        view.load_tracks(cx);
        view.load_recommendations(cx);
        view
    });
    let harness = cx.new(|_| Harness {
        playlist_view: view.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    wait_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.tracks.len() == 20 && !view.recommendations.is_loading
        })
    });
    redraw(cx);

    scroll_by(cx, 600.);
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    assert!(bar.contains(&cx.debug_bounds("sort-Name").expect("sort").center()));

    while cx.debug_bounds("sort-Name").is_some() {
        scroll_by(cx, 10.);
    }
    let bar = cx.debug_bounds("sticky-header").expect("the sticky header");
    if let Some(last_row) = cx.debug_bounds("track-row-19") {
        assert!(last_row.bottom() <= bar.bottom(), "{last_row:?} {bar:?}");
    }
}
