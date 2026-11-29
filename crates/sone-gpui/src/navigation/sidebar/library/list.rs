use std::rc::Rc;

use gpui_kit::*;

use super::entry::{EntryTarget, LibraryEntry};
use super::render::render_list;
use super::row::render_skeleton_row;
use super::view_mode::ListView;
use super::virtual_rows::HEADER_HEIGHT;
use super::LibraryPanel;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::button::Button;
use crate::collection::Library;
use crate::empty_state::{EmptySize, EmptyState};
use crate::menu::{MenuHost, PlaylistDraft};
use crate::navigation::sidebar::SidebarMode;
use crate::navigation::LibraryFilter;
use crate::window_layout::AdaptiveLayout;

pub(super) const DATE_WIDTH: f32 = 90.;
pub(super) const CREATOR_WIDTH: f32 = 130.;

pub(super) fn render_column(text: String, width: f32, theme: &DerivedTheme) -> Div {
    div()
        .w(px(width))
        .flex_shrink_0()
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(TypeRole::BodySmall.weight())
        .text_color(theme.text_faint)
        .truncate()
        .child(text)
}

impl LibraryPanel {
    pub(super) fn has_column_headers(&self) -> bool {
        self.mode.has_columns() && self.view == ListView::List && !self.is_collapsed()
    }

    pub(super) fn render_column_headers(&self, theme: &DerivedTheme) -> Div {
        div()
            .debug_selector(|| "library-column-headers".into())
            .w_full()
            .h(px(HEADER_HEIGHT))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .pb_1()
            .child(
                div()
                    .flex_1()
                    .pl(px(50.))
                    .text_size(px(11.))
                    .text_color(theme.text_faint)
                    .child("Title"),
            )
            .child(render_column("Date added".into(), DATE_WIDTH, theme))
            .child(render_column("Creator".into(), CREATOR_WIDTH, theme))
    }

    pub(super) fn measure_cells(&self, window_width: f32, cx: &App) -> (f32, usize) {
        let min_size = match (self.view, self.mode == SidebarMode::Fullscreen) {
            (ListView::CompactGrid, false) => 52.,
            (ListView::CompactGrid, true) => 96.,
            (_, false) => 100.,
            (_, true) => 180.,
        };
        let min_size = match AdaptiveLayout::uses_mobile_shell(cx) {
            true => match self.view {
                ListView::CompactGrid => 64.,
                _ => 120.,
            },
            false => min_size,
        };
        let measured = self.list_width.get().unwrap_or(268.);
        let width = measured.min(window_width) - 12.;
        let columns = ((width / min_size).floor() as usize).max(1);
        ((width / columns as f32).floor(), columns)
    }

    fn render_create_prompt(&self) -> EmptyState {
        EmptyState::new("Create your first playlist")
            .size(EmptySize::Compact)
            .action(
                div().mx_auto().mt_3().child(
                    Button::new("create-playlist", "Create playlist")
                        .selector("create-playlist")
                        .on_click(|_, window, cx| {
                            let draft = PlaylistDraft::New {
                                track_ids: Vec::new(),
                                folder_id: None,
                            };
                            MenuHost::open_playlist_dialog(draft, window, cx);
                        }),
                ),
            )
    }

    pub(super) fn render_library_list(
        &self,
        entries: &Rc<Vec<LibraryEntry>>,
        window_width: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let list = div()
            .id("library-list")
            .debug_selector(|| "library-list".into())
            .size_full();
        let is_loading = Library::global(cx).read(cx).is_loading();
        let is_empty = entries
            .iter()
            .all(|entry| matches!(entry.target, EntryTarget::Loved));
        if !is_loading && !is_empty {
            return list.child(self.render_virtual_items(entries.clone(), window_width, theme, cx));
        }
        list.overflow_y_scroll()
            .track_scroll(self.scroll_handle.base_handle())
            .px(px(6.))
            .pb_2()
            .child(self.render_short_items(entries, is_loading, is_empty, window_width, theme, cx))
    }

    fn render_short_items(
        &self,
        entries: &[LibraryEntry],
        is_loading: bool,
        is_empty: bool,
        window_width: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let (cell_size, _) = self.measure_cells(window_width, cx);
        let rows: Vec<_> = entries
            .iter()
            .map(|entry| self.render_entry(entry, cell_size, theme, cx))
            .collect();
        let is_grid = self.view.is_grid() && !self.is_collapsed();
        let has_headers = self.has_column_headers();
        let list = match is_grid {
            true => render_list()
                .flex_row()
                .flex_wrap()
                .w_full()
                .min_w_0()
                .gap(px(0.)),
            false => render_list(),
        }
        .children(has_headers.then(|| self.render_column_headers(theme)))
        .children(rows)
        .children(
            (0..if is_loading { 5 } else { 0 })
                .map(|index| div().w_full().child(render_skeleton_row(index, theme))),
        );
        if is_loading || self.is_collapsed() {
            return list;
        }
        let query = &self.query;
        let is_plain_playlists = query.kind == Some(LibraryFilter::Playlists)
            && query.owner.is_none()
            && !query.is_downloaded_only
            && query.text.is_empty();
        if is_plain_playlists && is_empty && self.current_folder().is_none() {
            return list.child(self.render_create_prompt());
        }
        if query.has_chips() || !query.text.is_empty() {
            return match is_empty {
                true => {
                    list.child(EmptyState::new(self.describe_no_results()).size(EmptySize::Compact))
                }
                false => list,
            };
        }
        match (is_empty, self.current_folder().is_some()) {
            (true, false) => list.child(self.render_create_prompt()),
            (true, true) => {
                list.child(EmptyState::new("This folder is empty").size(EmptySize::Compact))
            }
            _ => list,
        }
    }

    pub(super) fn describe_no_results(&self) -> SharedString {
        let query = &self.query;
        if !query.text.is_empty() {
            return format!("No results for \"{}\"", query.text).into();
        }
        match (query.is_downloaded_only, query.kind) {
            (true, _) => "Nothing downloaded here yet",
            (false, Some(LibraryFilter::Albums)) => "No favorite albums yet",
            (false, Some(LibraryFilter::Artists)) => "No followed artists yet",
            (false, Some(LibraryFilter::Mixes)) => "No favorite mixes yet",
            (false, _) => "Nothing here yet",
        }
        .into()
    }
}
