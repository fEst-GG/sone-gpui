use gpui_kit::{point, px, size, Modifiers, Pixels, TestAppContext, VisualTestContext};

use super::test_support::{draw, is_open, open_layout, open_layout_on, open_root};
use super::{Drawer, DrawerTab};
use crate::artwork::pipeline_tests::{cut_connection, download_playlist, forget_images};
use crate::artwork::{to_tidal_image_url, ArtworkCache};
use crate::collection::test_support::wait_until;
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget};
use crate::navigation::AppView;
use crate::window_chrome::TitleBarMode;
use crate::window_layout::AdaptiveLayout;

const QUEUE_BUTTON: [&str; 2] = [
    "drawer-button-Play queue-active",
    "drawer-button-Play queue-idle",
];
const LYRICS_BUTTON: [&str; 2] = ["drawer-button-Lyrics-active", "drawer-button-Lyrics-idle"];

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn click_button(cx: &mut VisualTestContext, button: [&'static str; 2]) {
    let selector = button
        .into_iter()
        .find(|selector| cx.debug_bounds(selector).is_some())
        .expect("no drawer button");
    click(cx, selector);
}

fn is_button_active(cx: &mut VisualTestContext, button: [&'static str; 2]) -> bool {
    cx.debug_bounds(button[0]).is_some()
}

fn settle(cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        draw(cx);
        let Some(root) = cx.debug_bounds("now-playing-drawer") else {
            return true;
        };
        cx.debug_bounds("drawer-panel")
            .is_none_or(|panel| panel.origin.y - root.origin.y <= px(0.5))
    });
}

#[gpui_kit::test]
fn the_player_bar_buttons_open_and_close_the_drawer_with_their_tab(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1, 2]);
    assert!(!is_open(cx));

    click_button(cx, QUEUE_BUTTON);
    assert!(is_open(cx));
    assert!(is_button_active(cx, QUEUE_BUTTON));
    assert!(!is_button_active(cx, LYRICS_BUTTON));

    click_button(cx, LYRICS_BUTTON);
    assert!(is_open(cx));
    assert!(is_button_active(cx, LYRICS_BUTTON));
    assert!(!is_button_active(cx, QUEUE_BUTTON));

    click_button(cx, LYRICS_BUTTON);
    assert!(!is_open(cx));
    assert!(!is_button_active(cx, LYRICS_BUTTON));
}

#[gpui_kit::test]
fn the_cover_in_the_player_bar_toggles_the_drawer(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);

    click(cx, "track-art");
    assert!(is_open(cx));
    settle(cx);
    assert!(cx.debug_bounds("drawer-panel").is_some());

    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(false, cx)));
    click(cx, "track-art");
    assert!(is_open(cx));
}

fn open_drawer(cx: &mut VisualTestContext) {
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keystroke: &str) {
    cx.simulate_keystrokes(keystroke);
    draw(cx);
}

#[gpui_kit::test]
fn escape_closes_a_menu_over_the_drawer_before_the_drawer(cx: &mut TestAppContext) {
    let cx = open_root(cx, TitleBarMode::Native);
    open_drawer(cx);
    cx.update(|window, cx| {
        let target = MenuTarget::Media(MediaTarget::Artist {
            artist_id: 9,
            name: "Daft Punk".into(),
        });
        MenuHost::open(
            target,
            MenuAnchor::Cursor(point(px(300.), px(300.))),
            window,
            cx,
        );
    });
    draw(cx);

    press(cx, "escape");
    assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
    assert!(is_open(cx));

    press(cx, "escape");
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn escape_closes_the_drawer_before_it_leaves_fullscreen(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    cx.update(|window, _| window.toggle_fullscreen());

    press(cx, "escape");
    assert!(!is_open(cx));
    assert!(cx.update(|window, _| window.is_fullscreen()));

    press(cx, "escape");
    assert!(!cx.update(|window, _| window.is_fullscreen()));
}

#[gpui_kit::test]
fn the_close_button_and_a_backdrop_click_close_the_drawer(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    click(cx, "drawer-close");
    assert!(!is_open(cx));
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("drawer-panel").is_none()
    });

    cx.update(|_, cx| {
        Drawer::global(cx).update(cx, |drawer, cx| {
            drawer.set_open(true, cx);
            drawer.hold_slide(0.5, cx);
        })
    });
    draw(cx);
    let panel = cx.debug_bounds("drawer-panel").unwrap();
    assert!(panel.origin.y > px(100.), "the panel is still sliding in");
    cx.simulate_click(point(px(600.), px(10.)), Modifiers::default());
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn a_click_inside_the_panel_keeps_the_drawer_open(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    let title = cx.debug_bounds("drawer-title").unwrap();
    cx.simulate_click(title.center(), Modifiers::default());
    assert!(is_open(cx));
}

#[gpui_kit::test]
fn the_chosen_tab_is_kept_while_the_drawer_is_closed(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    click(cx, "drawer-tab-Credits");
    click(cx, "drawer-close");
    assert!(!is_open(cx));

    click(cx, "track-art");

    assert!(is_open(cx));
    assert_eq!(
        cx.update(|_, cx| Drawer::global(cx).read(cx).tab(cx)),
        DrawerTab::Credits
    );
}

#[gpui_kit::test]
fn navigating_closes_the_drawer(cx: &mut TestAppContext) {
    let (fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    fixture.layout.update(cx, |layout, cx| {
        layout.navigate(
            AppView::Album {
                album_id: 901,
                title: "Album 1".into(),
            },
            cx,
        )
    });
    assert!(!is_open(cx));

    open_drawer(cx);
    fixture.layout.update(cx, |layout, cx| layout.go_back(cx));
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn nothing_is_drawn_while_no_track_is_loaded(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[]);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    draw(cx);
    assert!(cx.debug_bounds("drawer-panel").is_none());
}

#[gpui_kit::test]
fn the_panel_slides_in_and_is_removed_after_it_slid_out(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    assert!(cx.debug_bounds("drawer-panel").is_none());
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    draw(cx);
    let initial_top = cx.debug_bounds("drawer-panel").unwrap().origin.y;
    settle(cx);
    let final_top = cx.debug_bounds("drawer-panel").unwrap().origin.y;
    assert!(initial_top > final_top);
    assert!(final_top.abs() < px(1.));

    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.close(cx)));
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("drawer-panel").is_none()
    });
}

#[gpui_kit::test]
fn the_cover_fills_the_column_and_the_tabs_stay_on_one_line_when_narrow(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    let cover = cx.debug_bounds("drawer-cover").unwrap();
    assert_eq!(cover.size.width, px(460.));
    assert_eq!(cover.size.height, px(460.));

    cx.simulate_resize(size(px(700.), px(800.)));
    draw(cx);
    let queue = cx.debug_bounds("drawer-tab-Play queue").unwrap();
    let credits = cx.debug_bounds("drawer-tab-Credits").unwrap();
    assert_eq!(credits.origin.y, queue.origin.y);
    assert!(cx.debug_bounds("drawer-close").is_some());
}

#[gpui_kit::test]
fn the_tabs_fit_a_narrow_drawer_with_only_the_active_label(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    apply_window_size(cx, 1800., 800.);
    let labeled_lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();

    for width in [1800., 1200., 580.] {
        apply_window_size(cx, width, 800.);
        let row = cx.debug_bounds("drawer-tabs").unwrap();
        let credits = cx.debug_bounds("drawer-tab-Credits").unwrap();
        assert!(
            credits.right() <= row.right(),
            "{width}: {credits:?} {row:?}"
        );
    }
    let queue = cx.debug_bounds("drawer-tab-Play queue").unwrap();
    let lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();
    assert!(lyrics.size.width < labeled_lyrics.size.width);
    assert!(queue.size.width > lyrics.size.width);
    assert_eq!(lyrics.size.height, queue.size.height);
}

#[gpui_kit::test]
fn the_tab_labels_return_after_leaving_the_mobile_layout(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_layout(cx, &[1]);
    apply_window_size(cx, 580., 800.);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.toggle(cx)));
    draw(cx);
    let icon_only_lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();

    apply_window_size(cx, 1400., 800.);
    let lyrics = cx.debug_bounds("drawer-tab-Lyrics").unwrap();
    assert!(
        lyrics.size.width > icon_only_lyrics.size.width,
        "{lyrics:?}"
    );
}

fn apply_window_size(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    draw(cx);
}

fn drawer_top(mode: TitleBarMode, cx: &mut TestAppContext) -> Pixels {
    let cx = open_root(cx, mode);
    open_drawer(cx);
    cx.debug_bounds("now-playing-drawer").unwrap().origin.y
}

#[gpui_kit::test]
fn the_drawer_starts_below_the_custom_title_bar_only(cx: &mut TestAppContext) {
    assert_eq!(drawer_top(TitleBarMode::Custom, cx), px(32.));
    assert_eq!(drawer_top(TitleBarMode::Native, cx), px(0.));
    assert_eq!(drawer_top(TitleBarMode::Hidden, cx), px(0.));
}

#[gpui_kit::test]
fn going_back_with_no_history_keeps_the_drawer_open(cx: &mut TestAppContext) {
    let (fixture, cx) = open_layout(cx, &[1]);
    open_drawer(cx);
    fixture.layout.update(cx, |layout, cx| layout.go_back(cx));
    assert!(is_open(cx));
}

#[gpui_kit::test]
fn the_drawer_covers_of_a_downloaded_playlist_load_without_a_connection(cx: &mut TestAppContext) {
    let server = download_playlist(cx);
    forget_images(cx);
    cut_connection(cx);
    let request_count = server.requests_to("GET", "/images/").len();
    let tracks = [1, 2]
        .iter()
        .map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": format!("Song {id}"),
                "duration": 180,
                "artist": { "id": 1, "name": "Artist" },
                "album": { "id": 101, "title": "Album", "cover": "cv-101" },
            }))
            .unwrap()
        })
        .collect();
    let (fixture, cx) = open_layout_on(cx, server, tracks);
    open_drawer(cx);
    let cover = to_tidal_image_url("cv-101", 640).unwrap();
    let row_cover = to_tidal_image_url("cv-101", 80).unwrap();

    wait_until(cx, |cx| {
        [&cover, &row_cover]
            .iter()
            .all(|url| cx.update(|_, cx| cx.global::<ArtworkCache>().has_ready(url)))
    });

    assert_eq!(
        fixture.server.requests_to("GET", "/images/").len(),
        request_count
    );
}
