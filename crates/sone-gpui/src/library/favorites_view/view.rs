use std::rc::Rc;

use gpui_kit::base::ElementExt;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::v_virtual_list;
use gpui_kit::*;
use tidal_client::tidal_api::FavoriteKind;

use super::header::{HEADER_HEIGHT, TABS_HEIGHT};
use super::{FavoritesTab, FavoritesView, TrackMatch};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{describe_failure, Library};
use crate::library::track_list::{
    render_page_column, render_skeleton_row, COLUMN_HEADER_HEIGHT, ROW_HEIGHT,
};
use crate::library::track_row::TrackRow;
use crate::menu::TrackTarget;
use crate::navigation::{AppView, ViewSelected};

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

    fn item_height(&self, item: &ListItem) -> f32 {
        match item {
            ListItem::Header => HEADER_HEIGHT,
            ListItem::Tabs => TABS_HEIGHT,
            ListItem::ColumnHeader => COLUMN_HEADER_HEIGHT,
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
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match item {
            ListItem::Header => self.render_header(theme, window, cx),
            ListItem::Tabs => self.render_tabs(theme, cx),
            ListItem::ColumnHeader => self.render_column_header(theme, cx),
            ListItem::Skeleton => render_page_column()
                .px_8()
                .child(render_skeleton_row(true, theme))
                .into_any_element(),
            ListItem::Track(track_match) => self.render_track(index, *track_match, theme, cx),
            ListItem::Footer(count) => render_footer(*count, theme),
            ListItem::VideoRow(videos) => self.render_video_row(videos, theme, cx),
            ListItem::Empty => self.render_empty(theme, cx),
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
        let row = TrackRow {
            number: track_match.number,
            ..TrackRow::new(index, target, self.player.read(cx))
        };
        render_page_column()
            .px_8()
            .child(row.render(theme, cx, move |this, _, cx| this.play_track(track_id, cx)))
            .into_any_element()
    }

    fn render_empty(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> AnyElement {
        let is_filtered = !self.videos.loved_positions.is_empty();
        let kind = self.tab.kind();
        let error = Library::global(cx).read(cx).favorites_error(kind);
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
                format!("No videos match “{}”.", self.query),
            ),
        };
        let has_link = kind == FavoriteKind::Video && !is_filtered && error.is_none();
        div()
            .debug_selector(|| "favorites-empty".into())
            .py_16()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .children(icon.map(|icon| {
                svg()
                    .path(icon)
                    .size(px(48.))
                    .mb_4()
                    .text_color(theme.text_disabled)
            }))
            .child(
                div()
                    .mb_2()
                    .text_size(px(18.))
                    .font_weight(TypeRole::TitleLarge.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(theme.text_muted)
                    .child(text),
            )
            .children(has_link.then(|| {
                div()
                    .id("go-to-videos")
                    .mt_5()
                    .px_5()
                    .py_2()
                    .rounded_full()
                    .bg(theme.text_primary)
                    .text_size(px(13.))
                    .font_weight(TypeRole::LabelLarge.emphasized_weight())
                    .text_color(theme.bg_base)
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.9))
                    .child("Go to videos")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Explore))))
            }))
            .into_any_element()
    }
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
        let sizes = items
            .iter()
            .map(|item| size(px(0.), px(self.item_height(item))))
            .collect();
        let content_width = self.content_width.clone();
        let view = cx.entity();
        let view_id = view.entity_id();
        div()
            .relative()
            .size_full()
            .bg(linear_gradient(
                180.,
                linear_color_stop(theme.bg_surface, 0.),
                linear_color_stop(theme.bg_base, 1.),
            ))
            .on_prepaint(move |bounds, _, cx| {
                if content_width.replace(bounds.size.width) != bounds.size.width {
                    cx.defer(move |cx| cx.notify(view_id));
                }
            })
            .child(
                v_virtual_list(
                    view,
                    "favorites",
                    Rc::new(sizes),
                    move |this, range, window, cx| {
                        range
                            .filter_map(|index| {
                                let item = items.get(index)?;
                                Some(this.render_item(index, item, &theme, window, cx))
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.scroll_handle)
                .size_full(),
            )
            .child(Scrollbar::vertical(&self.scroll_handle))
    }
}
