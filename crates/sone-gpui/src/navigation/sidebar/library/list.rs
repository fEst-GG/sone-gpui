use gpui_kit::*;

use super::collect::{collect_entries, collect_folder_entries, collect_loved_entry};
use super::entry::EntryTarget;
use super::render::render_list;
use super::row::render_skeleton_row;
use super::view_mode::ListView;
use super::LibraryPanel;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::button::Button;
use crate::collection::Library;
use crate::empty_state::{EmptySize, EmptyState};
use crate::menu::{MenuHost, PlaylistDraft};
use crate::navigation::sidebar::SidebarMode;
use crate::navigation::LibraryFilter;
use crate::offline::Downloads;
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
    fn render_column_headers(&self, theme: &DerivedTheme) -> Div {
        div()
            .debug_selector(|| "library-column-headers".into())
            .w_full()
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

    fn measure_cells(&self, window_width: f32, cx: &App) -> (f32, usize) {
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

    pub(super) fn render_items(
        &self,
        window_width: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let library = Library::global(cx);
        let library = library.read(cx);
        let is_loading = library.is_loading();
        let downloads = Downloads::global(cx);
        let downloads = downloads.read(cx);
        let mut entries = match (self.current_folder(), is_loading) {
            (Some(folder), _) => {
                collect_folder_entries(library, downloads, &folder.id, self.user_id)
            }
            (None, true) => collect_loved_entry(library, downloads),
            (None, false) => collect_entries(library, downloads, self.user_id),
        };
        self.sort
            .sort(&mut entries, library, self.current_folder().is_none());
        entries.retain(|entry| self.query.matches(entry));
        let is_empty = entries
            .iter()
            .all(|entry| matches!(entry.target, EntryTarget::Loved));
        let (cell_size, _) = self.measure_cells(window_width, cx);
        let rows: Vec<_> = entries
            .iter()
            .map(|entry| self.render_entry(entry, cell_size, theme, cx))
            .collect();
        let is_grid = self.view.is_grid() && !self.is_collapsed();
        let has_headers =
            self.mode.has_columns() && self.view == ListView::List && !self.is_collapsed();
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
