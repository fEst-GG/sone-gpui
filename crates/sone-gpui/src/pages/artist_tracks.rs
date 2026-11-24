use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;

use super::api;
use super::controls::{render_source_buttons, shuffle_tracks};
use super::loading::{request, LoadState, PageError};
use super::page::{page_container, page_root, pulse, render_empty};
use super::play::{parse_tracks, play_tracks};
use super::view_all::artist_page_items;
use super::PageScroll;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::navigation::ViewSelected;
use crate::playback::{PlaybackSource, Player};

const PAGE_SIZE: u32 = 50;
const LOAD_MORE_DISTANCE: f32 = 200.;
const SKELETON_ROWS: usize = 10;

pub struct ArtistTracksView {
    artist_id: u64,
    artist_name: String,
    player: Entity<Player>,
    state: LoadState<()>,
    tracks: Vec<TidalTrack>,
    has_more: bool,
    next_offset: u32,
    is_loading_more: bool,
    scroll: PageScroll,
    _tasks: Vec<Task<()>>,
}

impl EventEmitter<ViewSelected> for ArtistTracksView {}

pub fn parse_page_tracks(raw: &Value) -> Vec<TidalTrack> {
    parse_tracks(&artist_page_items(raw))
        .into_iter()
        .map(|mut track| {
            track.backfill_artist();
            track
        })
        .collect()
}

impl ArtistTracksView {
    pub fn new(
        artist_id: u64,
        artist_name: String,
        player: Entity<Player>,
        scroll: PageScroll,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            artist_id,
            artist_name,
            player,
            state: LoadState::Loading,
            tracks: Vec::new(),
            has_more: false,
            next_offset: 0,
            is_loading_more: false,
            scroll,
            _tasks: Vec::new(),
        };
        view.fetch(0, cx);
        view
    }

    fn fetch(&mut self, offset: u32, cx: &mut Context<Self>) {
        let artist_id = self.artist_id;
        let task = request(
            cx,
            move |client| api::artist_top_tracks(client, artist_id, offset, PAGE_SIZE),
            move |this, result, cx| this.apply(offset, result, cx),
        );
        self._tasks.push(task);
    }

    fn apply(&mut self, offset: u32, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.is_loading_more = false;
        match result {
            Ok(raw) => {
                let page = parse_page_tracks(&raw);
                let item_count = artist_page_items(&raw).len() as u32;
                self.next_offset += item_count;
                self.has_more = item_count >= PAGE_SIZE;
                self.tracks.extend(page);
                self.state = LoadState::Ready(());
            }
            Err(error) if offset == 0 => self.state = LoadState::Failed(error),
            Err(error) => {
                self.has_more = false;
                log::warn!("[artist-tracks] more tracks failed: {}", error.message)
            }
        }
        cx.notify();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_more || !self.has_more {
            return;
        }
        self.is_loading_more = true;
        let offset = self.next_offset;
        self.fetch(offset, cx);
        cx.notify();
    }

    fn source_id(&self) -> String {
        format!("artist-tracks:{}", self.artist_id)
    }

    fn play(&mut self, start_id: Option<u64>, is_shuffled: bool, cx: &mut Context<Self>) {
        let tracks = if is_shuffled {
            shuffle_tracks(self.tracks.clone())
        } else {
            self.tracks.clone()
        };
        let source = PlaybackSource {
            id: self.source_id(),
            name: self.artist_name.clone().into(),
        };
        play_tracks(&self.player, tracks, start_id, source, cx);
    }

    fn render_skeleton(&self, theme: &DerivedTheme) -> Div {
        page_container().child(
            div()
                .px_8()
                .pt_6()
                .child(pulse(
                    div()
                        .w(px(192.))
                        .h(px(32.))
                        .rounded(px(4.))
                        .mb_6()
                        .bg(theme.bg_surface_hover),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children((0..SKELETON_ROWS).map(|_| {
                            pulse(
                                div()
                                    .h(px(56.))
                                    .rounded(px(4.))
                                    .bg(theme.bg_surface_hover.alpha(0.5)),
                            )
                        })),
                ),
        )
    }
}

impl Render for ArtistTracksView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.has_more && self.scroll.is_near_bottom(LOAD_MORE_DISTANCE) {
            cx.defer_in(window, |this, _, cx| this.load_more(cx));
        }
        let root = page_root(&theme);
        match &self.state {
            LoadState::Loading => {
                return root.child(self.render_skeleton(&theme)).into_any_element()
            }
            LoadState::Failed(error) => {
                return root
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_center()
                            .px_8()
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child("Couldn't load tracks"),
                            )
                            .child(
                                div()
                                    .mt_4()
                                    .max_w(px(448.))
                                    .text_size(px(14.))
                                    .text_color(theme.text_muted)
                                    .child(error.message.clone()),
                            ),
                    )
                    .into_any_element()
            }
            LoadState::Ready(()) => {}
        }
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let source_id = self.source_id();
        let is_this_source = player.source().is_some_and(|source| source.id == source_id);
        let columns = TrackColumns::PLAYLIST;
        let mut list = div().px_8().pb_8();
        if self.tracks.is_empty() {
            list = list.child(
                render_empty(&theme, "No tracks available").py_16().child(
                    div()
                        .mt_2()
                        .text_size(px(14.))
                        .text_color(theme.text_muted)
                        .child("This artist doesn't have any popular tracks yet."),
                ),
            );
        } else {
            list = list.child(render_track_header(columns, &theme));
            for (index, track) in self.tracks.iter().enumerate() {
                let is_active = is_this_source && current_id == Some(track.id);
                let track_id = track.id;
                list = list.child(render_track_row(
                    RowContent::new(index, track),
                    columns,
                    RowPlayback {
                        is_active,
                        is_playing_here: is_active && is_playing,
                    },
                    &theme,
                    cx,
                    move |this: &mut Self, _, _, cx| this.play(Some(track_id), false, cx),
                ));
            }
            if self.is_loading_more {
                for _ in 0..5 {
                    list = list.child(crate::library::track_list::render_skeleton_row(
                        false, &theme,
                    ));
                }
            }
        }
        root.child(
            page_container()
                .child(
                    div()
                        .px_8()
                        .pt_6()
                        .pb_4()
                        .child(
                            div()
                                .mb_1()
                                .text_size(px(32.))
                                .line_height(px(40.))
                                .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                                .text_color(theme.text_primary)
                                .child("Popular tracks"),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(theme.text_muted)
                                .child(self.artist_name.clone()),
                        ),
                )
                .child(div().px_8().py_4().child(render_source_buttons(
                    "artist-tracks",
                    &source_id,
                    &self.player,
                    &theme,
                    cx,
                    |this: &mut Self, cx| this.play(None, false, cx),
                    |this: &mut Self, cx| this.play(None, true, cx),
                )))
                .child(list),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::parse_page_tracks;

    #[test]
    fn page_rows_become_tracks_with_a_main_artist_backfilled() {
        let raw = json!({ "items": [
            { "data": { "id": 1, "title": "A", "duration": 10, "artists": [{ "id": 5, "name": "X" }] } },
            { "id": 2, "title": "B", "duration": 20 },
            { "data": { "nonsense": true } }
        ]});
        let tracks = parse_page_tracks(&raw);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].artist.as_ref().map(|artist| artist.id), Some(5));
    }
}
