use fake_tidal::Fault;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use sone_store::{FolderContents, FolderEntry, FolderItem, Playlist, ROOT_FOLDER_ID};

use super::{build_layout, current_view, Layout};
use crate::collection::test_support::{
    connect_library, open_library, serve_next_stream, wait_until,
};
use crate::navigation::{AppView, PlaylistSummary};

fn open(layout: &Entity<Layout>, url: &str, cx: &mut VisualTestContext) {
    layout.update(cx, |layout, cx| layout.open_deep_link(url, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn an_album_artist_or_mix_link_opens_its_page(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let (layout, cx) = build_layout(cx);

    open(&layout, "tidal://album/7", cx);
    assert_eq!(
        current_view(&layout, cx),
        AppView::Album {
            album_id: 7,
            title: String::new()
        }
    );

    open(&layout, "tidal://artist/8", cx);
    assert_eq!(
        current_view(&layout, cx),
        AppView::Artist {
            artist_id: 8,
            name: String::new()
        }
    );

    open(&layout, "tidal://mix/abc", cx);
    assert_eq!(
        current_view(&layout, cx),
        AppView::Mix {
            mix_id: "abc".into(),
            info: None
        }
    );
}

#[gpui_kit::test]
fn a_playlist_link_uses_the_library_copy_when_there_is_one(cx: &mut TestAppContext) {
    open_library(cx, |store| {
        store
            .replace_folders(&[FolderContents {
                folder_id: ROOT_FOLDER_ID.into(),
                entries: vec![FolderEntry {
                    item: FolderItem::Playlist(Playlist {
                        uuid: "p".into(),
                        title: "Road".into(),
                        ..Default::default()
                    }),
                    added_at: String::new(),
                }],
            }])
            .unwrap();
    });
    let (layout, cx) = build_layout(cx);

    open(&layout, "tidal://playlist/p", cx);
    let known = current_view(&layout, cx);
    open(&layout, "tidal://playlist/elsewhere", cx);
    let unknown = current_view(&layout, cx);

    let AppView::Playlist { playlist, .. } = known else {
        panic!("not a playlist: {known:?}");
    };
    assert_eq!(
        (playlist.uuid.as_str(), playlist.title.as_str()),
        ("p", "Road")
    );
    assert_eq!(
        unknown,
        AppView::Playlist {
            playlist: PlaylistSummary {
                uuid: "elsewhere".into(),
                ..Default::default()
            },
            is_user_playlist: false,
        }
    );
}

#[gpui_kit::test]
fn a_link_that_names_nothing_changes_nothing(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    let (layout, cx) = build_layout(cx);
    let before = current_view(&layout, cx);

    open(&layout, "tidal://video/1", cx);
    open(&layout, "https://example.com", cx);

    assert_eq!(current_view(&layout, cx), before);
}

#[gpui_kit::test]
fn a_track_link_plays_that_track(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    server.fail_next(
        "GET",
        "/tracks/5",
        Fault::Status(
            200,
            json!({ "id": 5, "title": "Linked", "duration": 90 }).to_string(),
        ),
    );
    serve_next_stream(&server);
    let (layout, cx) = build_layout(cx);
    let player = layout.read_with(cx, |layout, _| layout.player.clone());

    open(&layout, "tidal://track/5", cx);

    wait_until(cx, |cx| {
        player.read_with(cx, |player, _| {
            player.current_track().map(|track| track.id) == Some(5)
        })
    });
}
