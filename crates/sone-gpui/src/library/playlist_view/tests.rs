use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render,
    ScrollDelta, ScrollEvent, Styled, TestAppContext, Window,
};
use tidal_client::tidal_api::TidalTrack;

use super::PlaylistView;
use crate::appearance::DerivedTheme;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::navigation::PlaylistSummary;
use crate::playback::Player;
use crate::shell::{render_layout, render_page_area};

const TRACK_COUNT: usize = 200;

struct Harness {
    playlist_view: Entity<PlaylistView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div().size_full().child(render_layout(
            &theme,
            div().w(px(280.)),
            render_page_area(self.playlist_view.clone()),
            div().h(px(90.)),
        ))
    }
}

fn make_tracks() -> Vec<TidalTrack> {
    (0..TRACK_COUNT)
        .map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": format!("Track {id}"),
                "duration": 180,
            }))
            .unwrap()
        })
        .collect()
}

#[gpui_kit::test]
fn a_wheel_over_the_track_list_scrolls_the_playlist(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let playlist = PlaylistSummary {
        uuid: "playlist".into(),
        title: "Long".into(),
        image: None,
        number_of_tracks: Some(TRACK_COUNT as u32),
        number_of_videos: None,
        creator_id: None,
        creator_name: None,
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
