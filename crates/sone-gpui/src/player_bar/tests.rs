use std::cell::RefCell;
use std::rc::Rc;

use fake_tidal::{FakeTidal, HeldReply};
use gpui_kit::base::slider::SliderEvent;
use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, Modifiers, MouseButton,
    ParentElement, Render, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext,
    Window,
};

use super::PlayerBar;
use crate::collection::test_support::{connect_library, open_library, serve_next_stream};
use crate::maximized_player::MaximizedPlayer;
use crate::mini_player::MiniPlayer;
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::Drawer;
use crate::playback::{GaplessSettings, Player};

const POINTER_FRACTIONS: [f32; 4] = [0.1, 0.25, 0.75, 0.9];

struct Harness {
    player_bar: Entity<PlayerBar>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .child(self.player_bar.clone())
    }
}

struct HeldStreams {
    _server: FakeTidal,
    _replies: [HeldReply; 2],
}

fn open_player_bar(
    cx: &mut TestAppContext,
) -> (Entity<Player>, Entity<PlayerBar>, &mut VisualTestContext) {
    open_library(cx, |_| {});
    build_player_bar(cx)
}

fn build_player_bar(
    cx: &mut TestAppContext,
) -> (Entity<Player>, Entity<PlayerBar>, &mut VisualTestContext) {
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    cx.update(|cx| MiniPlayer::init(player.clone(), cx));
    let player_bar = cx.new(|cx| PlayerBar::new(player.clone(), cx));
    let harness = cx.new(|_| Harness {
        player_bar: player_bar.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1270.), px(400.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (player, player_bar, cx)
}

fn click_at_fraction(cx: &mut VisualTestContext, selector: &'static str, fraction: f32) {
    let bar = cx.debug_bounds(selector).unwrap();
    let x = bar.origin.x + bar.size.width * fraction;
    cx.simulate_click(point(x, bar.center().y), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_volume_under_the_pointer_is_its_fraction_of_the_bar(cx: &mut TestAppContext) {
    let (player, _, cx) = open_player_bar(cx);
    for fraction in POINTER_FRACTIONS {
        click_at_fraction(cx, "volume-bar", fraction);
        let volume = player.read_with(cx, |player, _| player.volume());
        assert!(
            (volume - fraction).abs() <= 0.01,
            "clicked at {fraction} of the bar, volume became {volume}"
        );
    }
}

#[gpui_kit::test]
fn the_seek_position_under_the_pointer_is_its_fraction_of_the_bar(cx: &mut TestAppContext) {
    let (_, player_bar, cx) = open_player_bar(cx);
    let released_ratios = Rc::new(RefCell::new(Vec::new()));
    let seek_slider = player_bar.read_with(cx, |player_bar, cx| {
        player_bar.transport.read(cx).seek_slider().clone()
    });
    let _subscription = cx.update(|_, cx| {
        let released_ratios = released_ratios.clone();
        cx.subscribe(&seek_slider, move |_, event: &SliderEvent, _| {
            if let SliderEvent::Release(value) = event {
                released_ratios.borrow_mut().push(value.end());
            }
        })
    });
    for fraction in POINTER_FRACTIONS {
        click_at_fraction(cx, "seek-bar", fraction);
    }
    let released_ratios = released_ratios.borrow();
    assert_eq!(released_ratios.len(), POINTER_FRACTIONS.len());
    for (ratio, fraction) in released_ratios.iter().zip(POINTER_FRACTIONS) {
        assert!(
            (ratio - fraction).abs() <= 0.01,
            "clicked at {fraction} of the bar, the seek ratio became {ratio}"
        );
    }
}

#[gpui_kit::test]
fn the_volume_knob_stays_visible_while_dragging_outside_the_slider(cx: &mut TestAppContext) {
    let (_, _, cx) = open_player_bar(cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let start_point = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    let outside_point = point(bar.origin.x - px(300.), bar.origin.y - px(200.));

    cx.simulate_mouse_move(start_point, None, Modifiers::default());
    cx.simulate_mouse_down(start_point, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(outside_point, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-knob").is_some());

    cx.simulate_mouse_up(outside_point, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("volume-knob").is_none());
}

#[gpui_kit::test]
fn the_volume_knob_stays_visible_when_a_drag_is_released_over_the_bar(cx: &mut TestAppContext) {
    let (_, _, cx) = open_player_bar(cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let on_bar = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    let outside = point(bar.origin.x - px(300.), bar.origin.y - px(200.));

    cx.simulate_mouse_move(on_bar, None, Modifiers::default());
    cx.simulate_mouse_down(on_bar, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(on_bar, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(on_bar, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("volume-knob").is_some());
}

#[gpui_kit::test]
fn the_slider_value_follows_the_player_volume(cx: &mut TestAppContext) {
    let (player, player_bar, cx) = open_player_bar(cx);
    player.update(cx, |player, cx| player.set_volume(0.3, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let slider = player_bar.read_with(cx, |player_bar, cx| {
        player_bar.volume_slider.read(cx).slider_value(cx)
    });
    assert!((slider - 0.3).abs() < 0.001);
}

#[gpui_kit::test]
fn a_wheel_change_during_a_drag_survives_the_release(cx: &mut TestAppContext) {
    let (player, _, cx) = open_player_bar(cx);
    let bar = cx.debug_bounds("volume-bar").unwrap();
    let on_bar = point(bar.origin.x + bar.size.width * 0.5, bar.center().y);
    let outside = point(bar.origin.x - px(300.), bar.origin.y - px(200.));

    cx.simulate_mouse_move(on_bar, None, Modifiers::default());
    cx.simulate_mouse_down(on_bar, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(on_bar, MouseButton::Left, Modifiers::default());
    let dragged_volume = player.read_with(cx, |player, _| player.volume());
    cx.simulate_event(ScrollEvent {
        position: on_bar,
        delta: ScrollDelta::Pixels(point(px(0.), px(10.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let scrolled_volume = player.read_with(cx, |player, _| player.volume());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_ne!(scrolled_volume, dragged_volume);
    assert_eq!(
        player.read_with(cx, |player, _| player.volume()),
        scrolled_volume
    );
}

#[gpui_kit::test]
fn the_volume_is_locked_at_full_while_bit_perfect_is_on(cx: &mut TestAppContext) {
    let (player, player_bar, cx) = open_player_bar(cx);
    player.update(cx, |player, cx| player.set_volume(0.4, cx));
    player.update(cx, |player, cx| {
        let settings = GaplessSettings {
            is_gapless: true,
            is_exclusive: false,
            is_bit_perfect: true,
        };
        player.apply_gapless_settings(settings, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let bar = cx.debug_bounds("volume-bar").unwrap();

    click_at_fraction(cx, "volume-bar", 0.9);
    cx.simulate_event(ScrollEvent {
        position: bar.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(10.))),
        ..Default::default()
    });
    cx.simulate_click(
        point(bar.origin.x - px(14.), bar.center().y),
        Modifiers::default(),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_eq!(player.read_with(cx, |player, _| player.volume()), 0.4);
    let locked_value = player_bar.read_with(cx, |player_bar, cx| {
        player_bar.volume_slider.read(cx).slider_value(cx)
    });
    assert_eq!(locked_value, 1.);

    player.update(cx, |player, cx| {
        let settings = GaplessSettings {
            is_gapless: true,
            is_exclusive: false,
            is_bit_perfect: false,
        };
        player.apply_gapless_settings(settings, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let unlocked_value = player_bar.read_with(cx, |player_bar, cx| {
        player_bar.volume_slider.read(cx).slider_value(cx)
    });
    assert_eq!(unlocked_value, 0.4);
}

fn play_one_track(player: &Entity<Player>, cx: &mut VisualTestContext) {
    play_track(
        player,
        serde_json::json!({
            "id": 1, "title": "Song", "duration": 180,
            "artist": { "id": 2, "name": "Artist" },
            "album": { "id": 3, "title": "Album", "cover": "a-b-c" },
        }),
        "playlist",
        cx,
    );
}

fn play_track(
    player: &Entity<Player>,
    track: serde_json::Value,
    source_kind: &str,
    cx: &mut VisualTestContext,
) {
    let track = serde_json::from_value(track).unwrap();
    let source = crate::playback::PlaybackSource {
        kind: source_kind.into(),
        id: "7".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(vec![track], 0, source, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_mini_player_button_sits_between_the_queue_and_fullscreen_buttons_while_a_track_is_loaded(
    cx: &mut TestAppContext,
) {
    let (player, _bar, cx) = open_player_bar(cx);
    assert!(cx.debug_bounds("mini-player").is_none());
    assert!(cx.debug_bounds("maximize").is_none());

    play_one_track(&player, cx);

    let queue = cx.debug_bounds("drawer-button-Play queue-idle").unwrap();
    let mini = cx.debug_bounds("mini-player").unwrap();
    let maximize = cx.debug_bounds("maximize").unwrap();
    assert!(queue.right() < mini.left());
    assert!(mini.right() < maximize.left());
    assert_eq!(mini.size, queue.size);
}

fn wait_for_width(cx: &mut VisualTestContext, width: f32) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while (read_art_width(cx) - width).abs() > 0.5 {
        assert!(
            std::time::Instant::now() < deadline,
            "the width never reached {width}"
        );
        std::thread::yield_now();
    }
}

fn read_art_width(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    f32::from(
        cx.debug_bounds("track-art-image")
            .expect("no track-art-image")
            .size
            .width,
    )
}

#[gpui_kit::test]
fn hovering_the_cover_grows_its_image_by_ten_percent_and_leaving_shrinks_it_back(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    serve_next_stream(&server);
    let (player, _bar, cx) = build_player_bar(cx);
    play_one_track(&player, cx);
    let cover = cx.debug_bounds("track-art").unwrap();
    assert_eq!(read_art_width(cx), 64.);

    cx.simulate_mouse_move(cover.center(), None, Modifiers::default());
    wait_for_width(cx, 70.4);
    let image = cx.debug_bounds("track-art-image").unwrap();
    assert!((image.center().x - cover.center().x).abs() < px(0.5));

    cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::default());
    wait_for_width(cx, 64.);
}

#[gpui_kit::test]
fn the_mini_player_button_toggles_the_mini_player_without_a_second_window_and_shows_its_state(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    serve_next_stream(&server);
    let (player, _bar, cx) = build_player_bar(cx);
    play_one_track(&player, cx);
    assert!(cx.debug_bounds("mini-player-icon-false").is_some());
    let windows = cx.update(|_, cx| cx.windows().len());

    let button = cx.debug_bounds("mini-player").unwrap();
    cx.simulate_click(button.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.update(|_, cx| cx.windows().len()), windows);
    assert!(cx.debug_bounds("mini-player-icon-true").is_some());
    assert!(!cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
    assert!(!cx.update(|_, cx| MaximizedPlayer::global(cx).read(cx).is_open()));

    cx.simulate_click(button.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(cx.update(|_, cx| cx.windows().len()), windows);
    assert!(cx.debug_bounds("mini-player-icon-false").is_some());
}

#[gpui_kit::test]
fn the_next_cover_starts_at_rest_when_the_pointer_was_over_the_last_one_as_it_went(
    cx: &mut TestAppContext,
) {
    let server = connect_library(cx, |_| {});
    for _ in 0..2 {
        serve_next_stream(&server);
    }
    let (player, _bar, cx) = build_player_bar(cx);
    play_one_track(&player, cx);
    let cover = cx.debug_bounds("track-art").unwrap();
    cx.simulate_mouse_move(cover.center(), None, Modifiers::default());
    wait_for_width(cx, 70.4);

    player.update(cx, |player, cx| player.end_session(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    play_one_track(&player, cx);

    assert_eq!(read_art_width(cx), 64.);
}

fn open_starting_player_bar(
    cx: &mut TestAppContext,
) -> (
    HeldStreams,
    Entity<Player>,
    Entity<PlayerBar>,
    &mut VisualTestContext,
) {
    let server = connect_library(cx, |_| {});
    let replies = [(); 2].map(|_| server.hold_next("GET", "playbackinfo"));
    let (player, player_bar, cx) = build_player_bar(cx);
    (
        HeldStreams {
            _server: server,
            _replies: replies,
        },
        player,
        player_bar,
        cx,
    )
}

fn record_selected_views(
    player_bar: &Entity<PlayerBar>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<AppView>>> {
    let views = Rc::new(RefCell::new(Vec::new()));
    let recorded_views = views.clone();
    cx.update(|_, cx| {
        cx.subscribe(
            player_bar,
            move |_, ViewSelected(view): &ViewSelected, _| {
                recorded_views.borrow_mut().push(view.clone());
            },
        )
        .detach();
    });
    views
}

fn click_selector(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn make_two_artist_track() -> serde_json::Value {
    serde_json::json!({
        "id": 1, "title": "Song", "duration": 180, "explicit": true,
        "artist": { "id": 2, "name": "Artist" },
        "artists": [{ "id": 2, "name": "Artist" }, { "id": 4, "name": "Guest" }],
        "album": { "id": 3, "title": "Album", "cover": "a-b-c" },
    })
}

#[gpui_kit::test]
fn the_title_opens_the_album_and_each_artist_opens_its_page(cx: &mut TestAppContext) {
    let (_held_streams, player, player_bar, cx) = open_starting_player_bar(cx);
    let views = record_selected_views(&player_bar, cx);
    play_track(&player, make_two_artist_track(), "playlist", cx);

    click_selector(cx, "track-title");
    click_selector(cx, "artist-link-2-0");
    click_selector(cx, "artist-link-4-1");

    assert_eq!(
        *views.borrow(),
        vec![
            AppView::Album {
                album_id: 3,
                title: "Album".into()
            },
            AppView::Artist {
                artist_id: 2,
                name: "Artist".into()
            },
            AppView::Artist {
                artist_id: 4,
                name: "Guest".into()
            },
        ]
    );
}

#[gpui_kit::test]
fn a_navigable_source_opens_and_another_one_is_plain_text(cx: &mut TestAppContext) {
    let (_held_streams, player, player_bar, cx) = open_starting_player_bar(cx);
    let views = record_selected_views(&player_bar, cx);
    play_track(&player, make_two_artist_track(), "album", cx);

    click_selector(cx, "track-source");
    assert_eq!(
        *views.borrow(),
        vec![AppView::Album {
            album_id: 7,
            title: "Road".into()
        }]
    );

    play_track(&player, make_two_artist_track(), "search", cx);
    click_selector(cx, "track-source");
    assert_eq!(views.borrow().len(), 1);
}

#[gpui_kit::test]
fn a_title_without_an_album_opens_nothing(cx: &mut TestAppContext) {
    let (_held_streams, player, player_bar, cx) = open_starting_player_bar(cx);
    let views = record_selected_views(&player_bar, cx);
    let mut track = make_two_artist_track();
    track.as_object_mut().unwrap().remove("album");
    play_track(&player, track, "playlist", cx);

    click_selector(cx, "track-title");

    assert!(views.borrow().is_empty());
}
