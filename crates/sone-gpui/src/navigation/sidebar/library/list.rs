use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::collect::{collect_entries, collect_folder_entries};
use super::entry::{EntryTarget, LibraryEntry};
use super::render::{open_menu_on_press, render_list};
use super::row::{render_skeleton_row, CellLayout, RowLabels};
use super::view_mode::ListView;
use super::LibraryPanel;
use crate::appearance::{render_loved_icon, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::collection::Library;
use crate::menu::{MenuHost, PlaylistDraft};
use crate::navigation::sidebar::SidebarMode;
use crate::navigation::LibraryFilter;
use crate::offline::Downloads;

const DATE_WIDTH: f32 = 90.;
const CREATOR_WIDTH: f32 = 130.;

fn render_column(text: String, width: f32, theme: &DerivedTheme) -> Div {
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

    fn render_thumbnail(&self, entry: &LibraryEntry, theme: &DerivedTheme) -> AnyElement {
        let is_artist = entry.image_kind == ImageKind::Artist;
        let frame = div()
            .size_full()
            .bg(theme.bg_surface_hover)
            .when(is_artist, |this| this.rounded_full());
        match (&entry.target, &entry.image) {
            (EntryTarget::Loved, _) => {
                render_loved_icon(15., Corners::all(px(4.))).into_any_element()
            }
            (EntryTarget::Folder(_), _) => frame
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .child(
                    svg()
                        .path("icons/folder-open.svg")
                        .size(px(18.))
                        .text_color(theme.text_faint),
                )
                .into_any_element(),
            (_, Some(url)) => {
                let image = TidalImage::new(Some(url.clone()), entry.image_kind);
                let image = match is_artist {
                    true => image.circle(),
                    false => image.rounded(px(4.)),
                };
                frame.child(image).into_any_element()
            }
            (_, None) => {
                let icon = match is_artist {
                    true => "icons/user.svg",
                    false => "icons/music.svg",
                };
                frame
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(svg().path(icon).size(px(16.)).text_color(theme.text_faint))
                    .into_any_element()
            }
        }
    }

    fn render_entry(
        &self,
        entry: &LibraryEntry,
        cell_size: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id: ElementId = SharedString::from(entry.key.clone()).into();
        let thumbnail = self.render_thumbnail(entry, theme);
        let is_active = entry.is_active(&self.current_view);
        let labels = || {
            RowLabels::new(entry.title.clone(), entry.subtitle.clone())
                .with_pin_marker(entry.is_pinned)
        };
        let row = match (self.is_collapsed(), self.view) {
            (true, _) | (false, ListView::List) => {
                let row = self.render_row(id, thumbnail, labels(), is_active, theme);
                match self.mode.has_columns() && !self.is_collapsed() {
                    true => row
                        .child(render_column(
                            entry.added_date().to_string(),
                            DATE_WIDTH,
                            theme,
                        ))
                        .child(render_column(entry.creator.clone(), CREATOR_WIDTH, theme)),
                    false => row,
                }
            }
            (false, ListView::CompactList) => {
                self.render_compact_row(id, thumbnail, entry.title.clone().into(), is_active, theme)
            }
            (false, ListView::Grid) => {
                let layout = CellLayout {
                    size: cell_size,
                    is_labeled: true,
                };
                self.render_cell(id, thumbnail, labels(), layout, is_active, theme)
            }
            (false, ListView::CompactGrid) => {
                let layout = CellLayout {
                    size: cell_size,
                    is_labeled: false,
                };
                self.render_cell(id, thumbnail, labels(), layout, is_active, theme)
            }
        };
        let row = self.make_pinned_draggable(row, entry, theme, cx);
        let row = match entry.menu_target(self.user_id) {
            Some(target) => row.on_mouse_down(MouseButton::Right, open_menu_on_press(target)),
            None => row,
        };
        let view = entry.view(self.user_id);
        let folder = match &entry.target {
            EntryTarget::Folder(folder) if !self.is_collapsed() => Some(folder.clone()),
            _ => None,
        };
        row.on_click(cx.listener(move |this, _, _, cx| match &folder {
            Some(folder) => this.open_folder(folder.clone(), cx),
            None => this.select(view.clone(), cx),
        }))
    }

    fn measure_cells(&self, window_width: f32) -> (f32, usize) {
        let min_size = match (self.view, self.mode == SidebarMode::Fullscreen) {
            (ListView::CompactGrid, false) => 52.,
            (ListView::CompactGrid, true) => 96.,
            (_, false) => 100.,
            (_, true) => 180.,
        };
        let measured = self.list_width.get().unwrap_or(268.);
        let width = measured.min(window_width) - 12.;
        let columns = ((width / min_size).floor() as usize).max(1);
        ((width / columns as f32).floor(), columns)
    }

    fn render_empty_text(&self, text: impl Into<SharedString>, theme: &DerivedTheme) -> Div {
        div()
            .w_full()
            .px_3()
            .py_8()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .text_size(px(14.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(theme.text_muted)
            .child(text.into())
    }

    fn render_create_prompt(&self, theme: &DerivedTheme) -> Div {
        self.render_empty_text("Create your first playlist", theme)
            .child(
                div()
                    .id("create-playlist")
                    .debug_selector(|| "create-playlist".into())
                    .mx_auto()
                    .mt_3()
                    .px_4()
                    .py_2()
                    .rounded_full()
                    .bg(theme.text_primary)
                    .text_size(px(14.))
                    .font_weight(TypeRole::LabelLarge.emphasized_weight())
                    .text_color(theme.bg_base)
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.9))
                    .child("Create playlist")
                    .on_click(|_, window, cx| {
                        let draft = PlaylistDraft::New {
                            track_ids: Vec::new(),
                            folder_id: None,
                        };
                        MenuHost::open_playlist_dialog(draft, window, cx);
                    }),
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
        if library.is_loading() {
            return render_list().children((0..5).map(|index| render_skeleton_row(index, theme)));
        }
        let downloads = Downloads::global(cx);
        let downloads = downloads.read(cx);
        let mut entries = match self.current_folder() {
            Some(folder) => collect_folder_entries(library, downloads, &folder.id, self.user_id),
            None => collect_entries(library, downloads, self.user_id),
        };
        self.sort
            .sort(&mut entries, library, self.current_folder().is_none());
        entries.retain(|entry| self.query.matches(entry));
        let is_empty = entries.is_empty();
        let is_bare = self.current_folder().is_none()
            && entries
                .iter()
                .all(|entry| matches!(entry.target, EntryTarget::Loved));
        let (cell_size, _) = self.measure_cells(window_width);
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
        .children(rows);
        if self.is_collapsed() {
            return list;
        }
        let query = &self.query;
        let is_plain_playlists = query.kind == Some(LibraryFilter::Playlists)
            && query.owner.is_none()
            && !query.is_downloaded_only
            && query.text.is_empty();
        if is_plain_playlists && is_bare {
            return list.child(self.render_create_prompt(theme));
        }
        if query.has_chips() || !query.text.is_empty() {
            return match is_empty {
                true => list.child(self.render_empty_text(self.describe_no_results(), theme)),
                false => list,
            };
        }
        match (is_bare, is_empty && self.current_folder().is_some()) {
            (true, _) => list.child(self.render_create_prompt(theme)),
            (_, true) => list.child(self.render_empty_text("This folder is empty", theme)),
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
