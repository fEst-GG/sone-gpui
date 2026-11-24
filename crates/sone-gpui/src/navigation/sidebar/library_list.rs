use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_store::FolderItem;

use super::Sidebar;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::Library;
use crate::navigation::library_items::{
    format_folder_subtitle, format_playlist_subtitle, is_own_playlist,
};
use crate::navigation::{AppView, LibraryFilter, PlaylistFolder, PlaylistSummary};

const LOVED_TRACKS_GRADIENT_START: u32 = 0x450af5;
const LOVED_TRACKS_GRADIENT_MIDDLE: u32 = 0x8e2de2;
const LOVED_TRACKS_GRADIENT_END: u32 = 0x00d2ff;

impl Sidebar {
    pub(super) fn render_row(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        title: SharedString,
        subtitle: SharedString,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let hover_bg = theme.border_subtle;
        let selector = format!("sidebar-{id}");
        let tooltip_text = title.clone();
        div()
            .id(id)
            .debug_selector(|| selector)
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .when(self.is_collapsed, |this| this.justify_center())
            .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
            .map(|this| {
                if is_active {
                    this.bg(theme.hl_med)
                } else {
                    this.hover(move |style| style.bg(hover_bg))
                }
            })
            .child(
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(thumbnail),
            )
            .when(!self.is_collapsed, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(19.25))
                                .font_weight(TypeRole::TitleSmall.weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .text_size(px(12.))
                                .line_height(px(16.5))
                                .font_weight(TypeRole::BodySmall.weight())
                                .text_color(theme.text_faint)
                                .truncate()
                                .child(subtitle),
                        ),
                )
            })
    }

    pub(super) fn render_library_items(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        if Library::global(cx).read(cx).is_loading() {
            return render_list().children((0..5).map(|_| render_skeleton_row(theme)));
        }
        match self.active_filter {
            LibraryFilter::Playlists => self.render_playlists(theme, cx),
            LibraryFilter::Albums => self.render_albums(theme, cx),
            LibraryFilter::Artists => self.render_artists(theme, cx),
            LibraryFilter::Mixes => self.render_mixes(theme, cx),
        }
    }

    pub(super) fn render_empty_list(&self, text: &'static str, theme: &DerivedTheme) -> Div {
        render_list().when(!self.is_collapsed, |this| {
            this.child(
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
                    .child(text),
            )
        })
    }

    fn render_playlists(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let entries = Library::global(cx).read(cx).root_entries();
        if entries.is_empty() {
            return self.render_empty_list("Create your first playlist", theme);
        }

        let loved_tracks = self
            .render_row(
                "loved-tracks".into(),
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_MIDDLE), 0.5),
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_END), 1.),
                    ))
                    .child(div().absolute().inset_0().bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_START), 0.),
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_MIDDLE).alpha(0.), 0.5),
                    )))
                    .child(
                        svg()
                            .path("icons/heart-filled.svg")
                            .size(px(15.))
                            .text_color(white()),
                    )
                    .into_any_element(),
                "Loved Tracks".into(),
                "Collection".into(),
                self.current_view == AppView::Favorites,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.navigate(AppView::Favorites, cx)));

        let rows: Vec<Stateful<Div>> = entries
            .iter()
            .map(|entry| match &entry.item {
                FolderItem::Folder(folder) => self.render_folder(&folder.into(), theme, cx),
                FolderItem::Playlist(playlist) => self.render_playlist(&playlist.into(), theme, cx),
            })
            .collect();
        render_list().child(loved_tracks).children(rows)
    }

    fn render_folder(
        &self,
        folder: &PlaylistFolder,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let view = AppView::PlaylistFolder(folder.clone());
        let is_active = matches!(
            &self.current_view,
            AppView::PlaylistFolder(current_folder) if current_folder.id == folder.id
        );
        self.render_row(
            SharedString::from(format!("folder-{}", folder.id)).into(),
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.bg_surface_hover)
                .child(
                    svg()
                        .path("icons/folder-open.svg")
                        .size(px(18.))
                        .text_color(theme.text_faint),
                )
                .into_any_element(),
            folder.name.clone().into(),
            format_folder_subtitle(folder.total_number_of_items).into(),
            is_active,
            theme,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
    }

    fn render_playlist(
        &self,
        playlist: &PlaylistSummary,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_active = matches!(
            &self.current_view,
            AppView::Playlist { playlist: current, .. } if current.uuid == playlist.uuid
        );
        let view = AppView::Playlist {
            playlist: playlist.clone(),
            is_user_playlist: is_own_playlist(playlist, self.user_id),
        };
        self.render_row(
            SharedString::from(format!("playlist-{}", playlist.uuid)).into(),
            div()
                .size_full()
                .bg(theme.bg_surface_hover)
                .child(TidalImage::new(
                    playlist
                        .image
                        .as_deref()
                        .and_then(|id| to_tidal_image_url(id, 80)),
                    ImageKind::Playlist,
                ))
                .into_any_element(),
            playlist.title.clone().into(),
            format_playlist_subtitle(playlist, self.user_id).into(),
            is_active,
            theme,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
    }
}

pub(super) fn render_list() -> Div {
    div().flex().flex_col().gap(px(1.))
}

fn render_skeleton_row(theme: &DerivedTheme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(6.))
        .py_2()
        .child(
            div()
                .size(px(40.))
                .flex_shrink_0()
                .rounded(px(4.))
                .bg(theme.hl_med),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().h(px(14.)).w_3_4().rounded(px(4.)).bg(theme.hl_med))
                .child(div().h(px(12.)).w_1_2().rounded(px(4.)).bg(theme.hl_med)),
        )
}
