use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::entry::{EntryTarget, LibraryEntry};
use super::list::{render_column, CREATOR_WIDTH, DATE_WIDTH};
use super::render::open_menu_on_press;
use super::row::{render_cell, CellLayout, RowLabels};
use super::view_mode::ListView;
use super::LibraryPanel;
use crate::appearance::{render_loved_icon, DerivedTheme};
use crate::artwork::{ImageKind, TidalImage};
use crate::media_row::{MediaRow, PlayHandler, RowStyle};
use crate::pages::play::play_media;
use crate::playlist_drop::accept_drops;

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

    pub(super) fn render_entry(
        &self,
        entry: &LibraryEntry,
        cell_size: f32,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id: ElementId = SharedString::from(entry.key.clone()).into();
        let thumbnail = self.render_thumbnail(entry, theme);
        let is_active = entry.is_active(&self.current_view);
        let play: Option<PlayHandler> = entry.play_target().map(|(target, name)| {
            let player = self.player.clone();
            Rc::new(move |_: &mut Window, cx: &mut App| {
                play_media(target.clone(), name.clone(), player.clone(), cx)
            }) as PlayHandler
        });
        let selector = format!("sidebar-{id}");
        let make_row = |thumbnail: AnyElement, style: RowStyle, title: &str| {
            let play = play.clone();
            MediaRow::new(id.clone(), style, thumbnail, title.to_string())
                .selector(selector.clone())
                .cover_selector(format!("{selector}-cover"))
                .tooltip_text(title.to_string())
                .with_active(is_active)
                .when_some(play, |row, play| {
                    row.on_play(move |window, cx| play(window, cx))
                })
        };
        let make_cell = |thumbnail: AnyElement, layout: CellLayout| {
            let labels = RowLabels::new(entry.title.clone(), entry.subtitle.clone());
            render_cell(
                id.clone(),
                thumbnail,
                labels,
                layout,
                play.clone(),
                is_active,
                theme,
            )
        };
        match (self.is_collapsed(), self.view) {
            (true, _) | (false, ListView::List) => {
                let row = make_row(thumbnail, RowStyle::Sidebar, &entry.title)
                    .subtitle(entry.subtitle.clone())
                    .with_collapsed(self.is_collapsed())
                    .when(entry.is_pinned, |row| {
                        row.marker(
                            svg()
                                .path("icons/pin.svg")
                                .size(px(11.))
                                .flex_shrink_0()
                                .text_color(theme.accent),
                        )
                    });
                let row = match self.mode.has_columns() && !self.is_collapsed() {
                    true => row
                        .child(render_column(
                            entry.added_date().to_string(),
                            DATE_WIDTH,
                            theme,
                        ))
                        .child(render_column(entry.creator.clone(), CREATOR_WIDTH, theme)),
                    false => row,
                };
                self.finish_entry(row, entry, theme, cx)
            }
            (false, ListView::CompactList) => self.finish_entry(
                make_row(thumbnail, RowStyle::Compact, &entry.title),
                entry,
                theme,
                cx,
            ),
            (false, ListView::Grid) => {
                let layout = CellLayout {
                    size: cell_size,
                    is_labeled: true,
                };
                self.finish_entry(make_cell(thumbnail, layout), entry, theme, cx)
            }
            (false, ListView::CompactGrid) => {
                let layout = CellLayout {
                    size: cell_size,
                    is_labeled: false,
                };
                self.finish_entry(make_cell(thumbnail, layout), entry, theme, cx)
            }
        }
    }

    fn finish_entry<E>(
        &self,
        row: E,
        entry: &LibraryEntry,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement
    where
        E: StatefulInteractiveElement + IntoElement,
    {
        let row = self.make_pinned_draggable(row, entry, theme, cx);
        let row = match &entry.target {
            EntryTarget::Playlist(playlist) if entry.is_own => accept_drops(row, playlist, theme),
            _ => row,
        };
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
        .into_any_element()
    }
}
