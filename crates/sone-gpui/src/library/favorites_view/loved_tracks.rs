use gpui_kit::*;
use sone_store::StoreError;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::sort_preference::SORT_PREFERENCE;
use super::{parse_rows, TRACKS_SOURCE_ID};
use crate::collection::Library;
use crate::library::track_sort::TrackSort;
use crate::offline::Downloads;
use crate::playback::{is_video, PlaybackSource, Player};

pub fn build_loved_source() -> PlaybackSource {
    PlaybackSource {
        kind: "favorites".into(),
        id: TRACKS_SOURCE_ID.into(),
        name: "Loved Tracks".into(),
    }
}

pub(super) fn find_first_playable_id(queue: &[TidalTrack], cx: &App) -> Option<u64> {
    let downloads = Downloads::global(cx).read(cx);
    queue
        .iter()
        .map(|track| track.id)
        .find(|track_id| downloads.is_playable(*track_id, cx))
}

pub(super) fn play_queue_at(
    player: &Entity<Player>,
    queue: Vec<TidalTrack>,
    track_id: u64,
    cx: &mut App,
) {
    let is_playable = Downloads::global(cx).read(cx).is_playable(track_id, cx);
    let index = queue
        .iter()
        .position(|track| track.id == track_id && !is_video(track) && is_playable);
    let Some(index) = index else {
        return;
    };
    player.update(cx, |player, cx| {
        player.play_queue(queue, index, build_loved_source(), cx)
    });
}

pub fn read_loved_tracks(cx: &mut App) -> Task<Result<Vec<TidalTrack>, StoreError>> {
    let collection = Library::global(cx).read(cx).collection().clone();
    let read_task = cx.background_executor().spawn(async move {
        let store = collection.store();
        let sort = store
            .preference(SORT_PREFERENCE)?
            .as_ref()
            .and_then(TrackSort::from_value)
            .unwrap_or_default();
        let mut tracks = parse_rows(store.favorites(FavoriteKind::Track)?, "track");
        sort.apply(&mut tracks);
        Ok::<_, StoreError>(tracks)
    });
    cx.spawn(async move |cx| {
        let tracks = read_task.await?;
        Ok(cx.update(|cx| {
            let library = Library::global(cx).read(cx);
            tracks
                .into_iter()
                .filter(|track| library.is_favorite(FavoriteKind::Track, &track.id.to_string()))
                .collect()
        }))
    })
}

pub fn play_loved_tracks(player: Entity<Player>, cx: &mut App) {
    let read_task = read_loved_tracks(cx);
    cx.spawn(async move |cx| {
        let queue = match read_task.await {
            Ok(queue) => queue,
            Err(e) => {
                log::warn!("[favorites] {e}");
                return;
            }
        };
        cx.update(|cx| {
            if let Some(track_id) = find_first_playable_id(&queue, cx) {
                play_queue_at(&player, queue, track_id, cx);
            }
        })
    })
    .detach();
}
