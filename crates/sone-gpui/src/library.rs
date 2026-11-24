use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::v_virtual_list;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::backend::AppState;
use crate::format::{format_date_added, format_duration};
use crate::navigation::{format_playlist_count, resolve_creator_name, PlaylistSummary};
use crate::playback::{PlaybackSource, Player};

const PAGE_SIZE: u32 = 100;
const PAGE_MAX_WIDTH: f32 = 1520.;
const HEADER_HEIGHT: f32 = 376.;
const COLUMN_HEADER_HEIGHT: f32 = 48.;
const ROW_HEIGHT: f32 = 60.;
const SKELETON_ROW_COUNT: usize = 10;
const LEADING_ITEM_COUNT: usize = 2;

pub struct PlaylistView {
    playlist: PlaylistSummary,
    is_user_playlist: bool,
    tracks: Vec<TidalTrack>,
    is_loading: bool,
    error: Option<SharedString>,
    player: Entity<Player>,
    _load_task: Task<()>,
    _player_observation: Subscription,
}

impl PlaylistView {
    pub fn new(
        playlist: PlaylistSummary,
        is_user_playlist: bool,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let playlist_id = playlist.uuid.clone();
        let load_task = cx.spawn(async move |this, cx| {
            let mut offset = 0;
            loop {
                let page = cx.read_global(|state: &AppState, _| {
                    let client = state.tidal_client.clone();
                    let playlist_id = playlist_id.clone();
                    state.spawn(async move {
                        client
                            .lock()
                            .await
                            .get_playlist_tracks_page(&playlist_id, offset, PAGE_SIZE, None, None)
                            .await
                    })
                });
                let page = match page
                    .await
                    .and_then(|result| result.map_err(|e| e.to_string()))
                {
                    Ok(page) => page,
                    Err(message) => {
                        log::warn!("[playlist] tracks failed to load: {message}");
                        this.update(cx, |this, cx| {
                            this.error = Some(message.into());
                            cx.notify();
                        })
                        .ok();
                        break;
                    }
                };
                let page_offset = offset as usize;
                let fetched = page.items.len() as u32;
                offset += fetched;
                let is_done = fetched == 0 || offset >= page.total_number_of_items;
                let is_updated = this
                    .update(cx, |this, cx| {
                        let source_id = this.playlist.uuid.clone();
                        this.player.update(cx, |player, _| {
                            player.append_to_queue(&source_id, page_offset, &page.items)
                        });
                        this.tracks.extend(page.items);
                        if is_done {
                            this.is_loading = false;
                        }
                        cx.notify();
                    })
                    .is_ok();
                if is_done || !is_updated {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                this.is_loading = false;
                cx.notify();
            })
            .ok();
        });
        let player_observation = cx.observe(&player, |_, _, cx| cx.notify());
        Self {
            playlist,
            is_user_playlist,
            tracks: Vec::new(),
            is_loading: true,
            error: None,
            player,
            _load_task: load_task,
            _player_observation: player_observation,
        }
    }

    fn row_count(&self) -> usize {
        if self.tracks.is_empty() && self.is_loading {
            SKELETON_ROW_COUNT
        } else {
            self.tracks.len()
        }
    }

    fn item_sizes(&self) -> Rc<Vec<Size<Pixels>>> {
        let mut sizes = vec![
            size(px(0.), px(HEADER_HEIGHT)),
            size(px(0.), px(COLUMN_HEADER_HEIGHT)),
        ];
        sizes.extend((0..self.row_count()).map(|_| size(px(0.), px(ROW_HEIGHT))));
        Rc::new(sizes)
    }

    fn play_from(&mut self, index: usize, cx: &mut Context<Self>) {
        let queue = self.tracks.clone();
        let source = PlaybackSource {
            id: self.playlist.uuid.clone(),
            name: self.playlist.title.clone().into(),
        };
        self.player
            .update(cx, |player, cx| player.play_queue(queue, index, source, cx));
    }

    fn render_header(&self, theme: &DerivedTheme) -> AnyElement {
        let creator = (!self.is_user_playlist)
            .then(|| resolve_creator_name(&self.playlist))
            .flatten();
        let track_count = if self.is_loading {
            self.playlist.number_of_tracks
        } else {
            Some(self.tracks.len() as u32)
        };
        render_page_column()
            .h(px(HEADER_HEIGHT))
            .child(
                div()
                    .px_8()
                    .pt_8()
                    .pb_8()
                    .flex()
                    .items_end()
                    .gap(px(28.))
                    .child(
                        div()
                            .size(px(232.))
                            .flex_shrink_0()
                            .rounded_lg()
                            .overflow_hidden()
                            .bg(theme.bg_surface_hover)
                            .shadow_2xl()
                            .child(TidalImage::new(
                                self.playlist
                                    .image
                                    .as_deref()
                                    .and_then(|id| to_tidal_image_url(id, 640)),
                                ImageKind::Playlist,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .pb_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(TypeRole::LabelMedium.emphasized_weight())
                                    .text_color(theme.text_secondary)
                                    .child("PLAYLIST"),
                            )
                            .child(
                                div()
                                    .text_size(px(42.))
                                    .line_height(px(52.5))
                                    .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .line_clamp(2)
                                    .child(self.playlist.title.clone()),
                            )
                            .when_some(creator, |this, creator| {
                                this.child(
                                    div()
                                        .mt_2()
                                        .text_size(px(14.))
                                        .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(creator),
                                )
                            })
                            .child(
                                div()
                                    .mt_2()
                                    .text_size(px(12.))
                                    .font_weight(TypeRole::LabelMedium.weight())
                                    .text_color(theme.text_muted)
                                    .child(
                                        format_playlist_count(
                                            track_count,
                                            self.playlist.number_of_videos,
                                        )
                                        .to_uppercase(),
                                    ),
                            ),
                    ),
            )
            .child(div().h(px(80.)))
            .into_any_element()
    }

    fn render_column_header(&self, theme: &DerivedTheme) -> AnyElement {
        let render_label = |text: &'static str| div().whitespace_nowrap().child(text);
        render_page_column()
            .px_8()
            .child(
                render_track_grid()
                    .py_3()
                    .mb_2()
                    .border_b_1()
                    .border_color(theme.bg_inset)
                    .text_size(px(12.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .child(render_cell(Column::Number).child(render_label("#")))
                    .child(render_cell(Column::Title).child(render_label("TITLE")))
                    .child(render_cell(Column::Artist).child(render_label("ARTIST")))
                    .child(render_cell(Column::Album).child(render_label("ALBUM")))
                    .when(self.is_user_playlist, |this| {
                        this.child(render_cell(Column::DateAdded).child(render_label("DATE ADDED")))
                    })
                    .child(render_cell(Column::Duration).child(render_label("TIME")))
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }

    fn render_track_row(
        &self,
        index: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(track) = self.tracks.get(index) else {
            return render_page_column()
                .px_8()
                .child(render_skeleton_row(self.is_user_playlist, theme))
                .into_any_element();
        };
        let player = self.player.read(cx);
        let is_active = player.current_track().map(|t| t.id) == Some(track.id);
        let is_playing_here = is_active && player.is_playing();
        let hover_bg = theme.hl_faint;
        let group = SharedString::from(format!("track-row-{index}"));
        let title_color = if is_active {
            theme.accent
        } else {
            theme.text_primary
        };
        render_page_column()
            .px_8()
            .child(
                render_track_grid()
                    .id(("track-row", index))
                    .group(group.clone())
                    .h(px(ROW_HEIGHT))
                    .rounded_md()
                    .cursor_pointer()
                    .when(is_active, |this| this.bg(hover_bg))
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if event.click_count() >= 2 {
                            this.play_from(index, cx);
                        }
                    }))
                    .child(render_cell(Column::Number).child(render_track_number(
                        index,
                        is_active,
                        is_playing_here,
                        group.clone(),
                        theme,
                    )))
                    .child(
                        render_cell(Column::Title)
                            .gap_3()
                            .child(
                                div()
                                    .size(px(40.))
                                    .flex_shrink_0()
                                    .rounded(px(4.))
                                    .overflow_hidden()
                                    .bg(theme.bg_surface_hover)
                                    .child(TidalImage::new(
                                        track
                                            .album
                                            .as_ref()
                                            .and_then(|album| album.cover.as_deref())
                                            .and_then(|id| to_tidal_image_url(id, 160)),
                                        ImageKind::Album,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .line_height(px(20.6))
                                            .font_weight(if is_active {
                                                TypeRole::TitleSmall.emphasized_weight()
                                            } else {
                                                TypeRole::TitleSmall.weight()
                                            })
                                            .text_color(title_color)
                                            .truncate()
                                            .child(format_display_title(track)),
                                    )
                                    .when(track.explicit == Some(true), |this| {
                                        this.child(render_explicit_badge(theme))
                                    }),
                            ),
                    )
                    .child(
                        render_cell(Column::Artist).child(
                            div()
                                .text_size(px(14.))
                                .font_weight(TypeRole::BodyMedium.weight())
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(format_artist_names(track)),
                        ),
                    )
                    .child(
                        render_cell(Column::Album).child(
                            div()
                                .text_size(px(14.))
                                .font_weight(TypeRole::BodyMedium.weight())
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(
                                    track
                                        .album
                                        .as_ref()
                                        .map(|album| album.title.clone())
                                        .unwrap_or_default(),
                                ),
                        ),
                    )
                    .when(self.is_user_playlist, |this| {
                        this.child(
                            render_cell(Column::DateAdded).child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(TypeRole::BodyMedium.weight())
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(
                                        track
                                            .date_added
                                            .as_deref()
                                            .map(format_date_added)
                                            .unwrap_or_default(),
                                    ),
                            ),
                        )
                    })
                    .child(
                        render_cell(Column::Duration)
                            .text_size(px(14.))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .child(format_duration(track.duration)),
                    )
                    .child(render_cell(Column::Actions)),
            )
            .into_any_element()
    }
}

impl Render for PlaylistView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let view = cx.entity();
        div()
            .size_full()
            .bg(linear_gradient(
                180.,
                linear_color_stop(theme.bg_surface, 0.),
                linear_color_stop(theme.bg_base, 1.),
            ))
            .child(
                v_virtual_list(
                    view,
                    "playlist-tracks",
                    self.item_sizes(),
                    move |this, range, _, cx| {
                        range
                            .map(|item| match item {
                                0 => this.render_header(&theme),
                                1 => this.render_column_header(&theme),
                                row => this.render_track_row(row - LEADING_ITEM_COUNT, &theme, cx),
                            })
                            .collect()
                    },
                )
                .size_full(),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .absolute()
                        .bottom_4()
                        .left_8()
                        .text_size(px(14.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_color(theme.text_muted)
                        .child(error),
                )
            })
    }
}

#[derive(Clone, Copy)]
enum Column {
    Number,
    Title,
    Artist,
    Album,
    DateAdded,
    Duration,
    Actions,
}

fn render_cell(kind: Column) -> Div {
    let cell = div().flex().items_center().min_w_0();
    match kind {
        Column::Number => cell.w(px(36.)).flex_shrink_0().justify_end(),
        Column::Title => cell.flex_grow(4.).flex_basis(px(0.)).min_w(px(200.)),
        Column::Artist | Column::Album => cell.flex_grow(2.).flex_basis(px(0.)).min_w(px(120.)),
        Column::DateAdded => cell.flex_grow(1.).flex_basis(px(0.)).min_w(px(100.)),
        Column::Duration => cell.w(px(72.)).flex_shrink_0().justify_end(),
        Column::Actions => cell.w(px(100.)).flex_shrink_0().justify_end(),
    }
}

fn render_track_grid() -> Div {
    div().w_full().flex().items_center().gap_4().px_4()
}

fn render_page_column() -> Div {
    div().mx_auto().w_full().max_w(px(PAGE_MAX_WIDTH))
}

fn render_track_number(
    index: usize,
    is_active: bool,
    is_playing_here: bool,
    group: SharedString,
    theme: &DerivedTheme,
) -> AnyElement {
    if is_playing_here {
        return div()
            .flex()
            .items_end()
            .gap(px(3.))
            .h_4()
            .children((0..3u64).map(|bar| {
                div()
                    .w(px(3.))
                    .h_full()
                    .rounded_full()
                    .bg(theme.accent)
                    .with_animation(
                        ElementId::NamedInteger("playing-bar".into(), bar),
                        Animation::new(Duration::from_millis(1000)).repeat(),
                        move |this, delta| {
                            let phase = (delta + bar as f32 * 0.2) % 1.;
                            let scale = 0.3 + 0.7 * (1. - (2. * phase - 1.).abs());
                            this.h(px(16. * scale))
                        },
                    )
            }))
            .into_any_element();
    }
    let number_color = if is_active {
        theme.accent
    } else {
        theme.text_muted
    };
    div()
        .child(
            div()
                .text_size(px(15.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(number_color)
                .group_hover(group.clone(), |style| style.invisible())
                .child((index + 1).to_string()),
        )
        .child(
            div()
                .absolute()
                .invisible()
                .group_hover(group, |style| style.visible())
                .child(
                    svg()
                        .path("icons/play-filled.svg")
                        .size(px(14.))
                        .text_color(theme.text_primary),
                ),
        )
        .relative()
        .flex()
        .items_center()
        .justify_end()
        .into_any_element()
}

fn render_explicit_badge(theme: &DerivedTheme) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .size(px(15.))
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.text_faint.alpha(0.15))
        .text_color(theme.text_muted)
        .text_size(px(9.))
        .line_height(px(9.))
        .font_weight(TypeRole::LabelSmall.emphasized_weight())
        .child("E")
}

fn render_skeleton_row(has_date_column: bool, theme: &DerivedTheme) -> impl IntoElement {
    let render_bar = |width: DefiniteLength, height: f32, color: Rgba| {
        div().w(width).h(px(height)).rounded(px(4.)).bg(color)
    };
    let faint_color = theme.bg_surface_hover.alpha(0.6);
    render_track_grid()
        .h(px(ROW_HEIGHT))
        .child(render_cell(Column::Number).child(render_bar(
            px(20.).into(),
            16.,
            theme.bg_surface_hover,
        )))
        .child(
            render_cell(Column::Title)
                .gap_3()
                .child(
                    div()
                        .size(px(40.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .bg(theme.bg_surface_hover),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(render_bar(relative(0.6), 16., theme.bg_surface_hover))
                        .child(render_bar(relative(0.4), 12., faint_color)),
                ),
        )
        .child(render_cell(Column::Artist).child(render_bar(relative(0.6), 14., faint_color)))
        .child(render_cell(Column::Album).child(render_bar(relative(0.6), 14., faint_color)))
        .when(has_date_column, |this| {
            this.child(render_cell(Column::DateAdded).child(render_bar(
                relative(0.4),
                14.,
                faint_color,
            )))
        })
        .child(render_cell(Column::Duration).child(render_bar(px(32.).into(), 14., faint_color)))
        .child(render_cell(Column::Actions))
}

pub fn format_display_title(track: &TidalTrack) -> String {
    match track
        .version
        .as_deref()
        .filter(|version| !version.is_empty())
    {
        Some(version) => format!("{} ({version})", track.title),
        None => track.title.clone(),
    }
}

pub fn format_artist_names(track: &TidalTrack) -> String {
    match &track.artists {
        Some(artists) if !artists.is_empty() => artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => track
            .artist
            .as_ref()
            .map(|artist| artist.name.clone())
            .unwrap_or_else(|| "Unknown Artist".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{format_artist_names, format_display_title};
    use tidal_client::tidal_api::TidalTrack;

    fn make_track(value: serde_json::Value) -> TidalTrack {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn versions_are_appended_to_the_title() {
        let track = make_track(serde_json::json!({
            "id": 1, "title": "Song", "duration": 200, "version": "Live"
        }));
        assert_eq!(format_display_title(&track), "Song (Live)");
        let plain = make_track(serde_json::json!({ "id": 1, "title": "Song", "duration": 200 }));
        assert_eq!(format_display_title(&plain), "Song");
    }

    #[test]
    fn all_artists_are_listed_before_falling_back_to_the_main_one() {
        let track = make_track(serde_json::json!({
            "id": 1, "title": "Song", "duration": 200,
            "artist": { "id": 1, "name": "Main" },
            "artists": [{ "id": 1, "name": "Main" }, { "id": 2, "name": "Guest" }]
        }));
        assert_eq!(format_artist_names(&track), "Main, Guest");
        let single = make_track(serde_json::json!({
            "id": 1, "title": "Song", "duration": 200,
            "artist": { "id": 1, "name": "Main" }
        }));
        assert_eq!(format_artist_names(&single), "Main");
        let unknown_artist =
            make_track(serde_json::json!({ "id": 1, "title": "Song", "duration": 200 }));
        assert_eq!(format_artist_names(&unknown_artist), "Unknown Artist");
    }
}
