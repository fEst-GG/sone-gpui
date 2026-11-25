use gpui_kit::*;
use tidal_client::tidal_api::{OnDupes, TidalTrack};

use super::PlaylistView;
use crate::backend::AppState;
use crate::collection::Library;
use crate::playback::PlaybackSource;
use crate::toast::{ToastKind, Toaster};

const BATCH_SIZE: u32 = 50;
const PAGE_SIZE: usize = 10;

#[derive(Default)]
pub(super) struct Recommendations {
    pool: Vec<TidalTrack>,
    page_index: usize,
    api_offset: u32,
    pub(super) is_loading: bool,
}

impl Recommendations {
    fn last_page_index(&self) -> usize {
        self.pool.len().div_ceil(PAGE_SIZE).saturating_sub(1)
    }

    pub(super) fn visible(&self) -> &[TidalTrack] {
        let start = self.page_index.min(self.last_page_index()) * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(self.pool.len());
        &self.pool[start..end]
    }

    fn show_next_page(&mut self) -> bool {
        let next = self.page_index.min(self.last_page_index()) + 1;
        let has_cached_page = next * PAGE_SIZE < self.pool.len();
        if has_cached_page {
            self.page_index = next;
        }
        has_cached_page
    }

    fn replace(&mut self, pool: Vec<TidalTrack>, api_offset: u32) {
        self.pool = pool;
        self.api_offset = api_offset;
        self.page_index = 0;
    }

    fn remove(&mut self, id: u64) -> usize {
        let index = self.pool.iter().position(|track| track.id == id);
        self.pool.retain(|track| track.id != id);
        index.unwrap_or(self.pool.len())
    }

    fn restore(&mut self, track: TidalTrack, index: usize) {
        if self.pool.iter().all(|existing| existing.id != track.id) {
            self.pool.insert(index.min(self.pool.len()), track);
        }
    }
}

async fn fetch_batch(uuid: String, offset: u32, cx: &mut AsyncApp) -> Option<Vec<TidalTrack>> {
    let request = cx.update(|cx| {
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        state.spawn(async move {
            client
                .get_playlist_recommendations(&uuid, offset, BATCH_SIZE)
                .await
        })
    });
    match request.await {
        Ok(Ok(page)) => Some(page.items),
        Ok(Err(error)) => {
            log::warn!("[playlist] recommendations failed to load: {error}");
            None
        }
        Err(error) => {
            log::warn!("[playlist] recommendations failed to load: {error}");
            None
        }
    }
}

impl PlaylistView {
    pub fn load_recommendations(&mut self, cx: &mut Context<Self>) {
        self.recommendations.is_loading = true;
        cx.notify();
        let uuid = self.playlist.uuid.clone();
        self._recommendations_task = Some(cx.spawn(async move |this, cx| {
            let pool = fetch_batch(uuid, 0, cx).await.unwrap_or_default();
            this.update(cx, |this, cx| {
                this.recommendations.replace(pool, 0);
                this.recommendations.is_loading = false;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn refresh_recommendations(&mut self, cx: &mut Context<Self>) {
        if self.recommendations.is_loading {
            return;
        }
        if self.recommendations.show_next_page() {
            cx.notify();
            return;
        }
        self.recommendations.is_loading = true;
        cx.notify();
        let uuid = self.playlist.uuid.clone();
        let next_offset = self.recommendations.api_offset + BATCH_SIZE;
        self._recommendations_task = Some(cx.spawn(async move |this, cx| {
            let mut offset = next_offset;
            let mut batch = fetch_batch(uuid.clone(), offset, cx).await;
            if batch.as_ref().is_some_and(Vec::is_empty) {
                offset = 0;
                batch = fetch_batch(uuid, offset, cx).await;
            }
            this.update(cx, |this, cx| {
                if let Some(pool) = batch.filter(|pool| !pool.is_empty()) {
                    this.recommendations.replace(pool, offset);
                }
                this.recommendations.is_loading = false;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn add_recommendation(&mut self, track: TidalTrack, cx: &mut Context<Self>) {
        let index = self.recommendations.remove(track.id);
        cx.notify();
        let uuid = self.playlist.uuid.clone();
        let track_id = track.id;
        let title = track.title.clone();
        let edit = Library::global(cx).read(cx).run_edit(
            move |collection| async move {
                collection
                    .add_tracks(&uuid, &[track_id], OnDupes::Fail)
                    .await
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let is_added = edit.await.is_ok();
            cx.update(|cx| {
                if is_added {
                    Toaster::show(
                        format!("Added \"{title}\" to playlist"),
                        ToastKind::Success,
                        cx,
                    );
                } else {
                    Toaster::show("Failed to add track", ToastKind::Error, cx);
                }
            });
            if !is_added {
                this.update(cx, |this, cx| {
                    this.recommendations.restore(track, index);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn play_recommendation(&mut self, index: usize, cx: &mut Context<Self>) {
        let queue = self.recommendations.visible().to_vec();
        if queue.get(index).is_none() {
            return;
        }
        let source = PlaybackSource {
            kind: "playlist-recs".into(),
            id: self.playlist.uuid.clone(),
            name: format!("{}: Recommended", self.playlist.title).into(),
        };
        self.player
            .update(cx, |player, cx| player.play_queue(queue, index, source, cx));
    }
}

#[cfg(test)]
mod tests {
    use tidal_client::tidal_api::TidalTrack;

    use super::{Recommendations, PAGE_SIZE};

    fn pool_of(count: u64) -> Recommendations {
        let mut recommendations = Recommendations::default();
        let tracks = (0..count)
            .map(|id| {
                serde_json::from_value::<TidalTrack>(
                    serde_json::json!({ "id": id, "title": "t", "duration": 1 }),
                )
                .unwrap()
            })
            .collect();
        recommendations.replace(tracks, 0);
        recommendations
    }

    fn ids(recommendations: &Recommendations) -> Vec<u64> {
        recommendations.visible().iter().map(|t| t.id).collect()
    }

    #[test]
    fn refresh_walks_the_pool_ten_at_a_time_and_then_asks_for_more() {
        let mut recommendations = pool_of(25);
        assert_eq!(ids(&recommendations), (0..10).collect::<Vec<_>>());
        assert!(recommendations.show_next_page());
        assert_eq!(ids(&recommendations), (10..20).collect::<Vec<_>>());
        assert!(recommendations.show_next_page());
        assert_eq!(ids(&recommendations), (20..25).collect::<Vec<_>>());
        assert!(!recommendations.show_next_page());
        assert_eq!(ids(&recommendations), (20..25).collect::<Vec<_>>());
    }

    #[test]
    fn a_page_past_the_end_shows_the_last_one_after_removals() {
        let mut recommendations = pool_of(PAGE_SIZE as u64 + 1);
        recommendations.show_next_page();
        recommendations.remove(PAGE_SIZE as u64);
        assert_eq!(ids(&recommendations), (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn a_restored_track_returns_to_its_place_and_is_not_added_twice() {
        let mut recommendations = pool_of(3);
        let track = recommendations.visible()[1].clone();
        recommendations.restore(track.clone(), 0);
        assert_eq!(recommendations.visible().len(), 3);
        let index = recommendations.remove(track.id);
        recommendations.restore(track.clone(), index);
        recommendations.restore(track, index);
        assert_eq!(ids(&recommendations), [0, 1, 2]);
    }
}
