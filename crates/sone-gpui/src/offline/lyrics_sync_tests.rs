use gpui_kit::{div, Context, IntoElement, Render, Window};
use serde_json::json;
use sone_store::{ListedTrack, OfflineCollection, OfflineMedia, PartialFile, TrackList};

use sone_offline::OfflineEvent;

use super::Downloads;
use crate::backend::AppState;
use crate::collection::test_support::{open_library, wait_until};
use crate::lyrics::test_support::seed_chain;

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui_kit::test]
fn a_finished_download_gets_its_lyrics_stored_when_the_library_reports_a_change(
    cx: &mut gpui_kit::TestAppContext,
) {
    open_library(cx, |_| {});
    let store = cx.update(|cx| AppState::global(cx).collection.store().clone());
    let collection = OfflineCollection::Album(7);
    store.enable_offline(&collection, 1).unwrap();
    let list = TrackList {
        header: json!({}),
        tracks: vec![ListedTrack {
            position: 0,
            track_id: 5,
            is_video: false,
            item: json!({ "id": 5, "title": "Song", "duration": 100 }),
        }],
        revision: None,
    };
    store.replace_track_list(&collection, &list, 1).unwrap();
    store.reconcile_offline_tracks(true, 1).unwrap();
    store.claim_offline_track(1).unwrap();
    let file = PartialFile {
        file_id: "f".into(),
        fingerprint: "FLAC".into(),
        segment_sizes: Vec::new(),
    };
    store.save_partial_file(5, &file).unwrap();
    store
        .finish_offline_track(5, "f", &OfflineMedia::default(), 1)
        .unwrap();
    cx.update(seed_chain);
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);

    cx.update(|_, cx| {
        Downloads::global(cx).update(cx, |downloads, cx| {
            downloads.handle_event(OfflineEvent::Changed, cx)
        })
    });

    wait_until(cx, |_| store.offline_lyrics(5).unwrap().is_some());
}
