use fake_tidal::Fault;
use gpui_kit::{px, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;

use super::test_support::{draw, make_tracks, open_layout_with, Fixture};
use super::{Drawer, DrawerTab};
use crate::collection::test_support::wait_until;
use crate::playback::ContentPrefs;
use crate::toast::{ToastKind, Toaster};

fn make_mix_response(ids: &[u64]) -> String {
    let items: Vec<_> = ids
        .iter()
        .map(|id| {
            json!({ "item": {
                "id": id, "title": format!("Song {id}"), "duration": 100,
                "artist": { "id": 700 + id, "name": format!("Artist {id}") },
                "album": { "id": 800 + id, "title": format!("Album {id}"), "cover": "a-b-c" }
            }})
        })
        .collect();
    json!({ "items": items }).to_string()
}

pub(super) fn make_track_with_mix() -> tidal_client::tidal_api::TidalTrack {
    let mut track = make_tracks(&[1]).remove(0);
    track.mixes = Some(json!({ "TRACK_MIX": "m1" }));
    track
}

pub(super) fn open_tab(
    cx: &mut TestAppContext,
    track: tidal_client::tidal_api::TidalTrack,
    tab: DrawerTab,
    prepare: impl FnOnce(&fake_tidal::FakeTidal),
) -> (Fixture, &mut VisualTestContext) {
    let (fixture, cx) = open_layout_with(cx, Vec::new());
    prepare(&fixture.server);
    fixture.player.update(cx, |player, cx| {
        let source = crate::playback::PlaybackSource {
            kind: "playlist".into(),
            id: "p".into(),
            name: "Road".into(),
        };
        player.play_queue(vec![track], 0, source, cx)
    });
    cx.update(|_, cx| {
        Drawer::global(cx).update(cx, |drawer, cx| {
            drawer.select_tab(tab, cx);
            drawer.set_open(true, cx)
        })
    });
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("drawer-panel")
            .is_some_and(|panel| panel.origin.y < px(0.5))
    });
    (fixture, cx)
}

pub(super) fn serve_mix(server: &fake_tidal::FakeTidal, ids: &[u64]) {
    server.fail_next("GET", "/pages/mix", Fault::Status(404, "{}".into()));
    server.fail_next(
        "GET",
        "/mixes/m1/items",
        Fault::Status(200, make_mix_response(ids)),
    );
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

pub(super) fn wait_for(cx: &mut VisualTestContext, selector: &'static str) {
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds(selector).is_some()
    });
}

fn read_queued_ids(fixture: &Fixture, cx: &VisualTestContext) -> Vec<u64> {
    fixture.player.read_with(cx, |player, _| {
        let manual = player.manual_queue().iter();
        manual
            .chain(player.context_queue())
            .map(|e| e.track.id)
            .collect()
    })
}

#[gpui_kit::test]
fn the_suggested_tab_shows_a_skeleton_and_then_the_tracks_of_the_track_mix(
    cx: &mut TestAppContext,
) {
    let mut held = None;
    let (fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        serve_mix(server, &[21, 22]);
        held = Some(server.hold_next("GET", "/mixes/m1/items"));
    });
    draw(cx);
    assert!(cx.debug_bounds("suggested-skeleton").is_some());
    assert!(cx.debug_bounds("suggested-row-0").is_none());

    held.unwrap().release();
    wait_for(cx, "suggested-row-1");

    assert!(cx.debug_bounds("suggested-skeleton").is_none());
    assert_eq!(
        fixture.server.requests_to("GET", "/mixes/m1/items").len(),
        1
    );
}

#[gpui_kit::test]
fn a_track_without_a_mix_shows_the_empty_state_without_a_request(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(
        cx,
        make_tracks(&[1]).remove(0),
        DrawerTab::Suggested,
        |_| {},
    );

    assert!(cx.debug_bounds("drawer-empty").is_some());
    assert!(cx.debug_bounds("suggested-skeleton").is_none());
    assert!(fixture
        .server
        .requests_to("GET", "/mixes/m1/items")
        .is_empty());
}

#[gpui_kit::test]
fn a_failed_mix_request_shows_the_empty_state(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        server.fail_next("GET", "/pages/mix", Fault::Status(404, "{}".into()));
        server.fail_next("GET", "/mixes/m1/items", Fault::Status(500, "{}".into()));
    });

    wait_for(cx, "drawer-empty");

    assert!(cx.debug_bounds("suggested-row-0").is_none());
}

#[gpui_kit::test]
fn a_click_on_a_suggested_row_or_its_add_button_queues_the_track(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        serve_mix(server, &[21, 22]);
    });
    wait_for(cx, "suggested-row-1");

    click(cx, "suggested-row-0");
    click(cx, "suggested-add-1");

    assert_eq!(read_queued_ids(&fixture, cx), [21, 22]);
    cx.update(|_, cx| {
        let messages = Toaster::global(cx).read(cx).messages();
        assert_eq!(
            messages,
            [
                (ToastKind::Success, "Added \"Song 21\" to queue".to_string()),
                (ToastKind::Success, "Added \"Song 22\" to queue".to_string())
            ]
        );
    });
    fixture.player.read_with(cx, |player, _| {
        let source = player.manual_queue()[0].source.as_ref().unwrap();
        assert_eq!((source.kind.as_str(), source.id.as_str()), ("album", "821"));
    });
}

#[gpui_kit::test]
fn a_blocked_suggested_track_cannot_be_queued(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        let items: Vec<_> = [(21, true), (22, false)]
            .iter()
            .map(|(id, is_explicit)| {
                json!({ "item": {
                    "id": id, "title": format!("Song {id}"), "duration": 100,
                    "explicit": is_explicit, "artist": { "id": 1, "name": "A" }
                }})
            })
            .collect();
        server.fail_next("GET", "/pages/mix", Fault::Status(404, "{}".into()));
        server.fail_next(
            "GET",
            "/mixes/m1/items",
            Fault::Status(200, json!({ "items": items }).to_string()),
        );
    });
    fixture.player.update(cx, |player, cx| {
        player.set_content_prefs(
            ContentPrefs {
                allow_explicit: false,
                allow_ai: true,
            },
            cx,
        )
    });
    wait_for(cx, "suggested-row-1");

    click(cx, "suggested-row-0");
    click(cx, "suggested-add-0");
    click(cx, "suggested-row-1");

    assert_eq!(read_queued_ids(&fixture, cx), [22]);
    cx.update(|_, cx| {
        assert_eq!(
            Toaster::global(cx).read(cx).messages(),
            [(ToastKind::Success, "Added \"Song 22\" to queue".to_string())]
        );
    });
}

#[gpui_kit::test]
fn a_click_on_the_cover_plays_the_suggested_track_without_queueing_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        serve_mix(server, &[21, 22]);
        crate::collection::test_support::serve_next_stream(server);
    });
    wait_for(cx, "suggested-cover-1");

    click(cx, "suggested-cover-1");

    wait_until(cx, |cx| {
        fixture
            .player
            .read_with(cx, |player, _| player.current_track().map(|t| t.id))
            == Some(22)
    });
    assert!(read_queued_ids(&fixture, cx).is_empty());
}

#[gpui_kit::test]
fn a_long_title_is_cut_in_the_queued_notice(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(cx, make_track_with_mix(), DrawerTab::Suggested, |server| {
        let long = "A very long song title that goes on and on";
        let body = json!({ "items": [{ "item": {
            "id": 31, "title": long, "duration": 100,
            "artist": { "id": 1, "name": "A" }
        }}]})
        .to_string();
        server.fail_next("GET", "/pages/mix", Fault::Status(404, "{}".into()));
        server.fail_next("GET", "/mixes/m1/items", Fault::Status(200, body));
    });
    wait_for(cx, "suggested-row-0");

    click(cx, "suggested-row-0");

    cx.update(|_, cx| {
        let messages = Toaster::global(cx).read(cx).messages();
        assert_eq!(
            messages,
            [(
                ToastKind::Success,
                "Added \"A very long song title that \u{2026}\" to queue".to_string()
            )]
        );
    });
}

pub(super) fn make_credits_json() -> String {
    json!([
        { "type": "Producer", "contributors": [{ "name": "Ann", "id": 9 }, { "name": "Bob" }] },
        { "type": "Mixer", "contributors": [{ "name": "Cy" }] }
    ])
    .to_string()
}

#[gpui_kit::test]
fn the_credits_tab_lists_the_details_roles_and_the_bio(cx: &mut TestAppContext) {
    let mut held = None;
    let (fixture, cx) = open_tab(
        cx,
        make_tracks(&[1]).remove(0),
        DrawerTab::Credits,
        |server| {
            server.fail_next(
                "GET",
                "/tracks/1/credits",
                Fault::Status(200, make_credits_json()),
            );
            server.fail_next(
                "GET",
                "/artists/501/bio",
                Fault::Status(200, json!({ "text": "Born in <b>Oz</b>." }).to_string()),
            );
            held = Some(server.hold_next("GET", "/tracks/1/credits"));
        },
    );
    draw(cx);
    assert!(cx.debug_bounds("credit-row-Title").is_some());
    assert!(cx.debug_bounds("credit-row-Producer").is_none());

    held.unwrap().release();
    wait_for(cx, "credit-row-Producer");
    wait_for(cx, "credits-bio");

    assert!(cx.debug_bounds("credit-row-Mixer").is_some());
    assert!(cx.debug_bounds("credit-row-Artists").is_some());
    assert!(cx.debug_bounds("credit-row-Album").is_some());
    assert!(cx.debug_bounds("credit-row-Released").is_none());
    assert_eq!(
        fixture.server.requests_to("GET", "/tracks/1/credits").len(),
        1
    );
}

#[gpui_kit::test]
fn the_credits_tab_shows_released_and_label_when_the_track_has_them(cx: &mut TestAppContext) {
    let mut track = make_tracks(&[1]).remove(0);
    track.copyright = Some("(c) Studio".into());
    track.album.as_mut().unwrap().release_date = Some("2020-05-01".into());
    let (_fixture, cx) = open_tab(cx, track, DrawerTab::Credits, |server| {
        server.fail_next(
            "GET",
            "/tracks/1/credits",
            Fault::Status(200, make_credits_json()),
        );
    });
    wait_for(cx, "credit-row-Producer");

    assert!(cx.debug_bounds("credit-row-Released").is_some());
    assert!(cx.debug_bounds("credit-row-Label").is_some());
}

#[gpui_kit::test]
fn a_track_without_credits_or_a_bio_shows_the_empty_state(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(
        cx,
        make_tracks(&[1]).remove(0),
        DrawerTab::Credits,
        |server| {
            server.fail_next("GET", "/tracks/1/credits", Fault::Status(500, "{}".into()));
        },
    );

    wait_for(cx, "drawer-empty");

    assert!(cx.debug_bounds("credit-row-Title").is_none());
}

#[gpui_kit::test]
fn a_bio_alone_keeps_the_details_visible(cx: &mut TestAppContext) {
    let (_fixture, cx) = open_tab(
        cx,
        make_tracks(&[1]).remove(0),
        DrawerTab::Credits,
        |server| {
            server.fail_next("GET", "/tracks/1/credits", Fault::Status(500, "{}".into()));
            server.fail_next(
                "GET",
                "/artists/501/bio",
                Fault::Status(200, json!({ "text": "A singer." }).to_string()),
            );
        },
    );

    wait_for(cx, "credits-bio");

    assert!(cx.debug_bounds("credit-row-Title").is_some());
    assert!(cx.debug_bounds("drawer-empty").is_none());
}
