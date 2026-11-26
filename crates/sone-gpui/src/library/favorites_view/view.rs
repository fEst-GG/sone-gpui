use std::rc::Rc;

use gpui_kit::base::ElementExt;
use gpui_kit::component::v_virtual_list;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_core::ErrorKind;
use tidal_client::tidal_api::FavoriteKind;

use super::header::{measure_header, measure_tabs, COLUMN_HEADER_HEIGHT};
use super::{FavoritesTab, FavoritesView, TrackMatch};
use crate::appearance::{render_scrollbar, DerivedTheme, SCROLLBAR_WIDTH};
use crate::button::Button;
use crate::collection::{describe_failure, Library};
use crate::empty_state::{EmptySize, EmptyState};
use crate::library::track_list::{render_page_column, render_skeleton_row, ROW_HEIGHT};
use crate::library::track_rows::{render_track_row, RowContent, RowPlayback, TrackColumns};
use crate::menu::TrackTarget;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::detail_header::HeaderMetrics;
use crate::pages::page::page_side_padding;
use crate::pages::page::render_list_backdrop;

const SKELETON_ROW_COUNT: usize = 10;
const FOOTER_HEIGHT: f32 = 68.;
const EMPTY_HEIGHT: f32 = 280.;

pub(super) enum ListItem {
    Header,
    Tabs,
    ColumnHeader,
    Skeleton,
    Track(TrackMatch),
    Footer(usize),
    VideoRow(Vec<TrackMatch>),
    Empty,
}

impl FavoritesView {
    fn list_items(&self, cx: &App) -> Vec<ListItem> {
        let mut items = vec![ListItem::Header, ListItem::Tabs];
        let is_loading = Library::global(cx)
            .read(cx)
            .is_loading_favorites(self.tab.kind());
        match self.tab {
            FavoritesTab::Tracks => self.push_tracks(&mut items, is_loading),
            FavoritesTab::Videos => self.push_videos(&mut items, is_loading),
        }
        items
    }

    fn push_tracks(&self, items: &mut Vec<ListItem>, is_loading: bool) {
        items.push(ListItem::ColumnHeader);
        if is_loading || !self.tracks.is_parsed {
            items.extend((0..SKELETON_ROW_COUNT).map(|_| ListItem::Skeleton));
            return;
        }
        items.extend(self.tracks.matches.iter().copied().map(ListItem::Track));
        items.push(match self.tracks.loved_positions.len() {
            0 => ListItem::Empty,
            count => ListItem::Footer(count),
        });
    }

    fn push_videos(&self, items: &mut Vec<ListItem>, is_loading: bool) {
        if self.videos.matches.is_empty() {
            if self.videos.is_parsed && !is_loading {
                items.push(ListItem::Empty);
            }
            return;
        }
        let rows = self.videos.matches.chunks(self.video_column_count());
        items.extend(rows.map(|row| ListItem::VideoRow(row.to_vec())));
    }

    fn item_height(&self, item: &ListItem, metrics: HeaderMetrics) -> f32 {
        match item {
            // The stacked header height follows title wrapping, so its slot uses the measured size.
            ListItem::Header => match metrics.is_stacked() {
                true => self
                    .header_size
                    .get()
                    .map(|size| f32::from(size.height))
                    .unwrap_or(measure_header(metrics)),
                false => measure_header(metrics),
            },
            ListItem::Tabs => measure_tabs(metrics),
            ListItem::ColumnHeader => match metrics.is_stacked() {
                true => 0.,
                false => COLUMN_HEADER_HEIGHT,
            },
            ListItem::Skeleton | ListItem::Track(_) => ROW_HEIGHT,
            ListItem::Footer(_) => FOOTER_HEIGHT,
            ListItem::VideoRow(_) => self.video_row_height(),
            ListItem::Empty => EMPTY_HEIGHT,
        }
    }

    fn render_item(
        &self,
        index: usize,
        item: &ListItem,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match item {
            ListItem::Header => self.render_header(theme, cx),
            ListItem::Tabs => self.render_tabs(cx),
            ListItem::ColumnHeader => self.render_column_header(theme, cx),
            ListItem::Skeleton => render_page_column()
                .px(page_side_padding(cx))
                .child(render_skeleton_row(true, theme, cx))
                .into_any_element(),
            ListItem::Track(track_match) => self.render_track(index, *track_match, theme, cx),
            ListItem::Footer(count) => render_footer(*count, theme),
            ListItem::VideoRow(videos) => self.render_video_row(videos, theme, cx),
            ListItem::Empty => self.render_empty(cx),
        }
    }

    fn render_track(
        &self,
        index: usize,
        track_match: TrackMatch,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(track) = self.tracks.tracks.get(track_match.position) else {
            return Empty.into_any_element();
        };
        let target = TrackTarget {
            track: track.clone(),
            playlist: None,
        };
        let track_id = track.id;
        let player = self.player.read(cx);
        let is_active = player.current_track().map(|current| current.id) == Some(track_id);
        let playback = RowPlayback {
            player: self.player.clone(),
            is_active,
            is_playing_here: is_active && player.is_playing(),
        };
        let content = RowContent {
            index,
            number: Some(track_match.number),
            target,
            on_add: None,
        };
        render_page_column()
            .px(page_side_padding(cx))
            .child(render_track_row(
                content,
                TrackColumns::FAVORITES,
                playback,
                theme,
                cx,
                move |this, _, _, cx| this.play_track(track_id, cx),
            ))
            .into_any_element()
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_filtered = !self.videos.loved_positions.is_empty();
        let kind = self.tab.kind();
        let tab_tracks = match self.tab {
            FavoritesTab::Tracks => &self.tracks,
            FavoritesTab::Videos => &self.videos,
        };
        let error = match tab_tracks.is_read_failed {
            true => Some(ErrorKind::Internal),
            false => Library::global(cx).read(cx).favorites_error(kind),
        };
        let (icon, title, text) = match (self.tab, is_filtered) {
            _ if error.is_some() => (
                Some("icons/heart.svg"),
                "Couldn't load favorites",
                error
                    .and_then(|kind| describe_failure(kind, "Something went wrong. Try again."))
                    .unwrap_or("Unable to reach TIDAL. Check your internet connection.")
                    .to_string(),
            ),
            (FavoritesTab::Tracks, _) => (
                Some("icons/heart.svg"),
                "No loved tracks yet",
                "Heart tracks on TIDAL to see them here.".to_string(),
            ),
            (FavoritesTab::Videos, false) => (
                Some("icons/clapperboard.svg"),
                "No favorite videos yet",
                "Favorite a video and it'll show up here.".to_string(),
            ),
            (FavoritesTab::Videos, true) => (
                None,
                "No results",
                format!(
                    "No videos match “{}”.",
                    self.filter.read(cx).text(cx).trim()
                ),
            ),
        };
        let has_link = kind == FavoriteKind::Video && !is_filtered && error.is_none();
        EmptyState::new(title)
            .size(EmptySize::Large)
            .message(text)
            .selector("favorites-empty")
            .when_some(icon, |this, icon| this.icon(icon))
            .when(has_link, |this| {
                this.action(
                    div().mt_5().child(
                        Button::new("go-to-videos", "Go to videos")
                            .selector("go-to-videos")
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Explore))),
                            ),
                    ),
                )
            })
            .into_any_element()
    }
}

fn pad_for_scrollbar(item: AnyElement) -> AnyElement {
    div().pr(px(SCROLLBAR_WIDTH)).child(item).into_any_element()
}

fn render_footer(count: usize, theme: &DerivedTheme) -> AnyElement {
    let plural = if count == 1 { "" } else { "S" };
    div()
        .py_6()
        .text_center()
        .text_size(px(13.))
        .text_color(theme.text_disabled)
        .child(format!("{count} TRACK{plural}"))
        .into_any_element()
}

impl Render for FavoritesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let items = Rc::new(self.list_items(cx));
        let metrics = HeaderMetrics::LOVED_TRACKS.resolve(cx);
        let sizes: Vec<_> = items
            .iter()
            .map(|item| size(px(0.), px(self.item_height(item, metrics))))
            .collect();
        let content_height = sizes.iter().map(|size| size.height).sum();
        let content_width = self.content_width.clone();
        let view = cx.entity();
        let view_id = view.entity_id();
        div()
            .relative()
            .size_full()
            .on_prepaint(move |bounds, _, cx| {
                if content_width.replace(bounds.size.width) != bounds.size.width {
                    cx.defer(move |cx| cx.notify(view_id));
                }
            })
            .child(render_list_backdrop(
                &theme,
                self.scroll_handle.base_handle().offset().y,
                content_height,
            ))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .bottom_0()
                    .right_0()
                    .child(
                        v_virtual_list(
                            view,
                            "favorites",
                            Rc::new(sizes),
                            move |this, range, _, cx| {
                                range
                                    .filter_map(|index| {
                                        let item = items.get(index)?;
                                        Some(pad_for_scrollbar(
                                            this.render_item(index, item, &theme, cx),
                                        ))
                                    })
                                    .collect()
                            },
                        )
                        .track_scroll(&self.scroll_handle)
                        .size_full(),
                    ),
            )
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.scroll_handle, &theme))
    }
}
