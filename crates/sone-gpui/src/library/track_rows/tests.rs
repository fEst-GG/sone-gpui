use gpui_kit::{
    div, px, size, AppContext, Context, Entity, EventEmitter, IntoElement, Modifiers,
    ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window,
};
use serde_json::json;
use tidal_client::tidal_api::TidalTrack;

use super::{render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns};
use crate::appearance::DerivedTheme;
use crate::navigation::ViewSelected;
use crate::pages::test_support::{open_page, open_player};
use crate::playback::Player;
use crate::window_layout::AdaptiveLayout;

struct RowsPage {
    player: Entity<Player>,
    tracks: Vec<TidalTrack>,
}

impl EventEmitter<ViewSelected> for RowsPage {}

impl Render for RowsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let header = render_track_header(TrackColumns::PLAYLIST, &theme, cx);
        div()
            .w_full()
            .child(header)
            .children(self.tracks.iter().enumerate().map(|(index, track)| {
                render_track_row(
                    RowContent::new(index, track),
                    TrackColumns::PLAYLIST,
                    RowPlayback {
                        player: self.player.clone(),
                        is_active: false,
                        is_playing_here: false,
                    },
                    &theme,
                    cx,
                    |_, _, _, _| {},
                )
            }))
    }
}

fn make_tracks(ids: &[u64]) -> Vec<TidalTrack> {
    ids.iter()
        .map(|id| {
            serde_json::from_value(json!({
                "id": id,
                "title": format!("Song {id}"),
                "duration": 180,
                "artist": { "id": 500 + id, "name": format!("Artist {id}") },
                "album": { "id": 900 + id, "title": format!("Album {id}"), "cover": "a-b-c" },
            }))
            .unwrap()
        })
        .collect()
}

fn resize_to(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx).update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn open_rows(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let player = open_player(cx);
    let tracks = make_tracks(&[1, 2]);
    let page = cx.new(|_| RowsPage { player, tracks });
    open_page(cx, page.into())
}

#[gpui_kit::test]
fn track_rows_on_mobile_drop_the_index_and_duration_columns(cx: &mut TestAppContext) {
    let cx = open_rows(cx);
    resize_to(cx, 620., 800.);

    let shown = [
        "track-row-0",
        "track-cover-0",
        "track-more-0",
        "heart-1-false",
    ]
    .map(|selector| (selector, cx.debug_bounds(selector).is_some()));
    assert_eq!(
        shown,
        [
            ("track-row-0", true),
            ("track-cover-0", true),
            ("track-more-0", true),
            ("heart-1-false", true),
        ]
    );
    let hidden = ["track-header", "track-number-0", "track-duration-0"]
        .map(|selector| (selector, cx.debug_bounds(selector).is_some()));
    assert_eq!(
        hidden,
        [
            ("track-header", false),
            ("track-number-0", false),
            ("track-duration-0", false),
        ]
    );

    resize_to(cx, 1200., 800.);
    let hidden = ["track-header", "track-number-0", "track-duration-0"]
        .map(|selector| (selector, cx.debug_bounds(selector).is_some()));
    assert_eq!(
        hidden,
        [
            ("track-header", true),
            ("track-number-0", true),
            ("track-duration-0", true),
        ]
    );
}

#[gpui_kit::test]
fn the_mobile_more_button_opens_a_menu_that_reopens_after_closing(cx: &mut TestAppContext) {
    let cx = open_rows(cx);
    resize_to(cx, 620., 800.);

    click(cx, "track-more-0");
    let menu = cx.debug_bounds("context-menu").expect("context menu");
    assert!(
        menu.origin.x >= px(0.) && menu.right() <= px(620.),
        "menu stays inside the window"
    );

    click(cx, "track-row-0");
    assert!(cx.debug_bounds("context-menu").is_none());

    click(cx, "track-more-0");
    assert!(cx.debug_bounds("context-menu").is_some());
}
