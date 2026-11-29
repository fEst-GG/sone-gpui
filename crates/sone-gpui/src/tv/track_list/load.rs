use gpui_kit::*;

use super::TvTrackList;
use crate::backend::AppState;
use crate::library::read_loved_tracks;
use crate::pages::loading::{LoadState, PageError};
use crate::pages::play::{
    fetch_first_tracks, fetch_track_page, MediaTarget, TrackPage, TRACK_PAGE_SIZE,
};

fn find_next_offset(offset: u32, page: &TrackPage) -> Option<u32> {
    let next_offset = offset + TRACK_PAGE_SIZE;
    (next_offset < page.total).then_some(next_offset)
}

impl TvTrackList {
    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self.next_offset = None;
        let page_task = match &self.target {
            MediaTarget::LovedTracks => {
                let read_task = read_loved_tracks(cx);
                cx.spawn(async move |_, _| {
                    let tracks = read_task
                        .await
                        .map_err(|e| PageError::from(e.to_string()))?;
                    Ok(TrackPage { tracks, total: 0 })
                })
            }
            MediaTarget::Album(_) | MediaTarget::Playlist(_) => self.fetch_page(0, cx),
            target => {
                let state = AppState::global(cx);
                let fetch_task = state.spawn(fetch_first_tracks(
                    state.tidal_client.clone(),
                    target.clone(),
                ));
                cx.spawn(async move |_, _| match fetch_task.await {
                    Ok(Ok(tracks)) => Ok(TrackPage { tracks, total: 0 }),
                    Ok(Err(error)) => Err(PageError::from(error)),
                    Err(message) => Err(PageError::from(message)),
                })
            }
        };
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = page_task.await;
            this.update(cx, |this, cx| this.apply(result, cx)).ok();
        }));
        cx.notify();
    }

    fn fetch_page(
        &self,
        offset: u32,
        cx: &mut Context<Self>,
    ) -> Task<Result<TrackPage, PageError>> {
        let state = AppState::global(cx);
        let fetch_task = state.spawn(fetch_track_page(
            state.tidal_client.clone(),
            self.target.clone(),
            offset,
        ));
        cx.spawn(async move |_, _| match fetch_task.await {
            Ok(Ok(page)) => Ok(page),
            Ok(Err(error)) => Err(PageError::from(error)),
            Err(message) => Err(PageError::from(message)),
        })
    }

    fn apply(&mut self, result: Result<TrackPage, PageError>, cx: &mut Context<Self>) {
        if let Err(error) = &result {
            log::warn!("[tv] {:?} failed to load: {}", self.target, error.message);
        }
        if let (MediaTarget::Album(_), Ok(page), true) =
            (&self.target, &result, self.title.is_empty())
        {
            if let Some(album) = page.tracks.first().and_then(|track| track.album.as_ref()) {
                self.title = album.title.clone().into();
            }
        }
        self.next_offset = result
            .as_ref()
            .ok()
            .and_then(|page| find_next_offset(0, page));
        self.state = LoadState::from_result(result.map(|page| page.tracks));
        self.bottom_detector.reset();
        cx.notify();
    }

    pub(super) fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(offset) = self.next_offset.take() else {
            return;
        };
        let page_task = self.fetch_page(offset, cx);
        self._more_task = Some(cx.spawn(async move |this, cx| {
            let result = page_task.await;
            this.update(cx, |this, cx| {
                this.append(offset, result);
                cx.notify();
            })
            .ok();
        }));
    }

    fn append(&mut self, offset: u32, result: Result<TrackPage, PageError>) {
        let page = match result {
            Ok(page) => page,
            Err(error) => {
                log::warn!("[tv] more of {:?} failed: {}", self.target, error.message);
                return;
            }
        };
        self.next_offset = find_next_offset(offset, &page);
        self.bottom_detector.reset();
        if let LoadState::Ready(tracks) = &mut self.state {
            tracks.extend(page.tracks);
        }
    }
}
