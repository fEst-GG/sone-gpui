use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::collect::{collect_entries, sort_by_recents};
use super::entry::{EntryTarget, LibraryEntry};
use super::render::{open_menu_on_press, render_list};
use super::row::{render_skeleton_row, RowLabels};
use super::LibraryPanel;
use crate::appearance::{render_loved_icon, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::collection::Library;
use crate::menu::{MenuHost, PlaylistDraft};
use crate::navigation::LibraryFilter;

impl LibraryPanel {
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
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = self.render_row(
            SharedString::from(entry.key.clone()).into(),
            self.render_thumbnail(entry, theme),
            RowLabels::new(entry.title.clone(), entry.subtitle.clone()),
            entry.is_active(&self.current_view),
            theme,
        );
        let row = match entry.menu_target(self.user_id) {
            Some(target) => row.on_mouse_down(MouseButton::Right, open_menu_on_press(target)),
            None => row,
        };
        let view = entry.view(self.user_id);
        row.on_click(cx.listener(move |this, _, _, cx| this.select(view.clone(), cx)))
    }

    fn render_empty_text(&self, text: &'static str, theme: &DerivedTheme) -> Div {
        div()
            .px_3()
            .py_8()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .text_size(px(14.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(theme.text_muted)
            .child(text)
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

    pub(super) fn render_items(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let library = Library::global(cx);
        let library = library.read(cx);
        if library.is_loading() {
            return render_list().children((0..5).map(|index| render_skeleton_row(index, theme)));
        }
        let mut entries = collect_entries(library, self.user_id);
        sort_by_recents(&mut entries, library);
        if let Some(kind) = self.kind {
            entries.retain(|entry| entry.is_of_kind(kind));
        }
        let is_empty = entries.is_empty();
        let is_bare = entries
            .iter()
            .all(|entry| matches!(entry.target, EntryTarget::Loved));
        let rows: Vec<_> = entries
            .iter()
            .map(|entry| self.render_entry(entry, theme, cx))
            .collect();
        let list = render_list().children(rows);
        if self.is_collapsed {
            return list;
        }
        match self.kind {
            None | Some(LibraryFilter::Playlists) if is_bare => {
                list.child(self.render_create_prompt(theme))
            }
            Some(LibraryFilter::Albums) if is_empty => {
                list.child(self.render_empty_text("No favorite albums yet", theme))
            }
            Some(LibraryFilter::Artists) if is_empty => {
                list.child(self.render_empty_text("No followed artists yet", theme))
            }
            Some(LibraryFilter::Mixes) if is_empty => {
                list.child(self.render_empty_text("No favorite mixes yet", theme))
            }
            _ => list,
        }
    }
}
